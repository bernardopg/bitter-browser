# Local compatibility assets

`daily-smoke.py` serves these pages and a four-second synthetic VP8 test
pattern with a silent Vorbis track on loopback. Regenerate the media with
the following command from this directory.

```sh
ffmpeg -f lavfi -i 'testsrc2=size=96x64:rate=8:duration=4' \
  -f lavfi -i 'anullsrc=r=48000:cl=mono:d=4' \
  -c:v libvpx -b:v 48k -g 8 -c:a libvorbis -shortest seek.webm
```

The WebSocket opens on load so media initialization has finished. The
echo handler handles exactly one small masked test message. It is only
for the private test server. Native clipboard and fullscreen gestures
require X11. No audio hardware or third-party media is needed.
