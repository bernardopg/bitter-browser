/*
 * The web process extension of an automated Bitter Browser.
 *
 * WebKit runs pages in a separate process, and only code inside that
 * process can see and change every request before it is sent. The browser
 * loads this library into the web process when it was started with
 * --automation, and never otherwise.
 *
 * The rules come from a file the browser writes next to this library. It
 * is read again whenever it changes, so a rule holds from the next
 * request on, also in a web process that was just created. Each line is
 * tab-separated:
 *
 *   H <name> <value>    add or replace a request header
 *   M <id>   <regex>    answer requests whose address matches with the
 *                       browser's made-up response number <id>
 *
 * A matching request is sent to the bitter-mock: scheme, which the
 * browser answers itself, at bitter-mock://HOST/rule/<id>?ADDRESS, where
 * HOST is the host of ADDRESS. The host matters: a made-up document is
 * the first party of the requests it makes, and the network process ends
 * a web process that sends requests for a first party whose site the
 * process was not given. A fixed host, such as "rule", is such a site,
 * and the engine then loaded the tab's current history entry again in a
 * new process, at times the page before the made-up one.
 *
 * It also tells the browser every message the engine writes to the
 * console of a page (the console API, uncaught errors, network and
 * security messages), as the user message "bitter-console" with
 * (level, source, text, source id, line): pages cannot see or change
 * this, unlike a script in the page.
 */
#include <webkit/webkit-web-process-extension.h>

#include <string.h>
#include <sys/stat.h>

typedef struct {
    GRegex *regex;
    char *id;
} Mock;

static char *rules_path = NULL;
static GPtrArray *mocks = NULL;
static GPtrArray *headers = NULL; /* name, value, name, value, ... */
static GPtrArray *redirects = NULL; /* Mock, with the target as its id */
static gboolean loaded = FALSE;
static struct stat loaded_stat;

static void mock_free(gpointer data)
{
    Mock *mock = data;
    g_regex_unref(mock->regex);
    g_free(mock->id);
    g_free(mock);
}

/* Reads the rules again when the file changed. */
static void reload_rules(void)
{
    struct stat now;
    g_autofree char *text = NULL;
    g_auto(GStrv) lines = NULL;

    if (rules_path == NULL || stat(rules_path, &now) != 0)
        return;
    if (loaded && now.st_ino == loaded_stat.st_ino && now.st_size == loaded_stat.st_size
        && now.st_mtim.tv_sec == loaded_stat.st_mtim.tv_sec
        && now.st_mtim.tv_nsec == loaded_stat.st_mtim.tv_nsec)
        return;
    if (!g_file_get_contents(rules_path, &text, NULL, NULL))
        return;
    loaded = TRUE;
    loaded_stat = now;
    g_ptr_array_set_size(mocks, 0);
    g_ptr_array_set_size(headers, 0);
    g_ptr_array_set_size(redirects, 0);

    lines = g_strsplit(text, "\n", -1);
    for (char **line = lines; *line != NULL; line++) {
        g_auto(GStrv) fields = g_strsplit(*line, "\t", 3);
        if (g_strv_length(fields) != 3)
            continue;
        if (strcmp(fields[0], "H") == 0) {
            g_ptr_array_add(headers, g_strdup(fields[1]));
            g_ptr_array_add(headers, g_strdup(fields[2]));
        } else if (strcmp(fields[0], "M") == 0) {
            GRegex *regex = g_regex_new(fields[2], G_REGEX_OPTIMIZE, 0, NULL);
            if (regex != NULL) {
                Mock *mock = g_new0(Mock, 1);
                mock->regex = regex;
                mock->id = g_strdup(fields[1]);
                g_ptr_array_add(mocks, mock);
            }
        } else if (strcmp(fields[0], "R") == 0) {
            GRegex *regex = g_regex_new(fields[2], G_REGEX_OPTIMIZE, 0, NULL);
            if (regex != NULL) {
                Mock *redirect = g_new0(Mock, 1);
                redirect->regex = regex;
                redirect->id = g_strdup(fields[1]);
                g_ptr_array_add(redirects, redirect);
            }
        }
    }
}

/* The address of made-up response <id> for the web address <uri>, with
 * the host of <uri> as its own (see the top of this file). */
static char *mock_address(const char *id, const char *uri)
{
    g_autoptr(GUri) parsed = g_uri_parse(uri, G_URI_FLAGS_ENCODED, NULL);
    const char *host = parsed != NULL ? g_uri_get_host(parsed) : NULL;
    g_autofree char *escaped = g_uri_escape_string(uri, NULL, FALSE);

    /* An address without a host (file:, data:) has no site, and neither
     * has bitter-mock:///rule/<id>?ADDRESS. */
    if (host == NULL || strpbrk(host, "/?#@[]") != NULL)
        host = "";
    /* An IPv6 address goes in brackets. */
    if (strchr(host, ':') != NULL)
        return g_strdup_printf("bitter-mock://[%s]/rule/%s?%s", host, id, escaped);
    return g_strdup_printf("bitter-mock://%s/rule/%s?%s", host, id, escaped);
}

static gboolean on_send_request(WebKitWebPage *page, WebKitURIRequest *request,
                                WebKitURIResponse *redirected, gpointer data)
{
    const char *uri = webkit_uri_request_get_uri(request);
    SoupMessageHeaders *list;

    (void)page;
    (void)redirected;
    (void)data;
    if (uri == NULL || (!g_str_has_prefix(uri, "http:") && !g_str_has_prefix(uri, "https:")))
        return FALSE;
    reload_rules();

    /* A request for the target itself is left alone: a rule whose
     * pattern covers its own target would never end. */
    for (guint i = 0; i < redirects->len; i++) {
        Mock *redirect = g_ptr_array_index(redirects, i);
        if (strcmp(uri, redirect->id) != 0 && g_regex_match(redirect->regex, uri, 0, NULL)) {
            webkit_uri_request_set_uri(request, redirect->id);
            uri = webkit_uri_request_get_uri(request);
            break;
        }
    }

    for (guint i = 0; i < mocks->len; i++) {
        Mock *mock = g_ptr_array_index(mocks, i);
        if (g_regex_match(mock->regex, uri, 0, NULL)) {
            g_autofree char *target = mock_address(mock->id, uri);
            webkit_uri_request_set_uri(request, target);
            return FALSE;
        }
    }

    list = webkit_uri_request_get_http_headers(request);
    if (list != NULL) {
        for (guint i = 0; i + 1 < headers->len; i += 2)
            soup_message_headers_replace(list, g_ptr_array_index(headers, i),
                                         g_ptr_array_index(headers, i + 1));
    }
    return FALSE;
}

static const char *console_level(WebKitConsoleMessageLevel level)
{
    switch (level) {
    case WEBKIT_CONSOLE_MESSAGE_LEVEL_ERROR:
        return "error";
    case WEBKIT_CONSOLE_MESSAGE_LEVEL_WARNING:
        return "warn";
    case WEBKIT_CONSOLE_MESSAGE_LEVEL_DEBUG:
        return "debug";
    case WEBKIT_CONSOLE_MESSAGE_LEVEL_INFO:
        return "info";
    default:
        return "log";
    }
}

static const char *console_source(WebKitConsoleMessageSource source)
{
    switch (source) {
    case WEBKIT_CONSOLE_MESSAGE_SOURCE_JAVASCRIPT:
        return "javascript";
    case WEBKIT_CONSOLE_MESSAGE_SOURCE_NETWORK:
        return "network";
    case WEBKIT_CONSOLE_MESSAGE_SOURCE_CONSOLE_API:
        return "console";
    case WEBKIT_CONSOLE_MESSAGE_SOURCE_SECURITY:
        return "security";
    default:
        return "other";
    }
}

static void on_console_message(WebKitWebPage *page, WebKitConsoleMessage *message, gpointer data)
{
    const char *text = webkit_console_message_get_text(message);
    const char *source_id = webkit_console_message_get_source_id(message);
    GVariant *parameters;
    WebKitUserMessage *user;

    (void)data;
    parameters = g_variant_new("(ssssu)", console_level(webkit_console_message_get_level(message)),
                               console_source(webkit_console_message_get_source(message)),
                               text != NULL ? text : "", source_id != NULL ? source_id : "",
                               webkit_console_message_get_line(message));
    user = webkit_user_message_new("bitter-console", parameters);
    webkit_web_page_send_message_to_view(page, user, NULL, NULL, NULL);
}

static void on_page_created(WebKitWebProcessExtension *extension, WebKitWebPage *page, gpointer data)
{
    (void)extension;
    (void)data;
    g_signal_connect(page, "send-request", G_CALLBACK(on_send_request), NULL);
    g_signal_connect(page, "console-message-sent", G_CALLBACK(on_console_message), NULL);
}

G_MODULE_EXPORT void webkit_web_process_extension_initialize_with_user_data(
    WebKitWebProcessExtension *extension, const GVariant *user_data)
{
    mocks = g_ptr_array_new_with_free_func(mock_free);
    headers = g_ptr_array_new_with_free_func(g_free);
    redirects = g_ptr_array_new_with_free_func(mock_free);
    if (user_data != NULL && g_variant_is_of_type((GVariant *)user_data, G_VARIANT_TYPE_STRING))
        rules_path = g_variant_dup_string((GVariant *)user_data, NULL);
    g_signal_connect(extension, "page-created", G_CALLBACK(on_page_created), NULL);
}
