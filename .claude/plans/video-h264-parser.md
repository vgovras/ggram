# Black video with sound: H.264 parser missing

Every video opens black in the viewer while its sound plays. That covers Telegram videos and GIFs, which are H.264 in MP4.

## Cause

- `gtk::MediaFile` plays through GstPlay / `decodebin3`.
  - `qtdemux` gives H.264 in `avc` stream format.
  - `openh264dec` accepts only `byte-stream`, so `decodebin3` needs `h264parse` between them.
- `h264parse` lives in `libgstvideoparsersbad.so` from `gstreamer1-plugins-bad-free`.
  - The `Dockerfile` doesn't install that package.
  - So neither `make run` nor the AppImage, which copies the container's plugins, has the parser.
- The coordinator reproduced it on the host, with the AppImage's own GTK and GStreamer and an H.264 / AAC test MP4:
  - GstPlay warns "Your GStreamer installation is missing a plug-in";
  - the stream keeps playing with sound, and its current image is `GdkEmptyPaintable` at size 0×0, so the frame is black.
  - The same run with `libgstvideoparsersbad.so` added to the plugin folder gives 640×360 `GLTexture` frames.
- A missing decoder is only a GstPlay warning, not a stream error. So `open_stream`'s fallback to the default app (`connect_error_notify`) never fires.
- Checked in the container: `gst-inspect-1.0 h264parse` finds nothing, and `gstreamer1-plugins-bad-free` 1.28.10 is available from Fedora 45 updates.

## Decision

- `Dockerfile`: add `gstreamer1-plugins-bad-free` to the GStreamer line of the first `dnf install`, next to `gstreamer1-plugin-openh264`.
  - `scripts/appimage.sh` needs no change: `linuxdeploy-plugin-gstreamer` copies every plugin in `/usr/lib64/gstreamer-1.0`, along with their libraries (`libgstcodecparsers-1.0`).
- `AGENTS.md`, Container gotchas:
  - **GTK 4.24 links GStreamer itself.** List `gstreamer1-plugins-bad-free` (`h264parse`, which `openh264dec` needs after `qtdemux`; without it, H.264 videos play sound over a black picture).
  - **AppImage and H.264.** Replace the outdated text. The AppImage bundles the container's plugins, `openh264` and `h264parse` included.
    - A missing decoder is a GstPlay warning, not a stream error, so the default-app fallback doesn't run for it.
    - Keep the untested notes on `pulsesrc`, `pipewiresrc` and libpulse.
- No Rust code changes.

## Acceptance criteria

- `make build` succeeds, and `gst-inspect-1.0 h264parse` finds the element in the container.
- `make fmt && make fast-check` is clean.
- The coordinator rebuilds the AppImage (`make appimage`). It contains `usr/lib/gstreamer-1.0/libgstvideoparsersbad.so` and `usr/lib/libgstcodecparsers-1.0.so.0`.
- With the new AppImage's libraries, the host probe plays the H.264 / AAC test MP4 with a non-empty frame (not `GdkEmptyPaintable`), and there is no "missing a plug-in" warning.
- At the review, the coordinator sends a before / after screenshot of the playing video as proof.
- `AGENTS.md` describes the new package and the AppImage's H.264 state as above.
- Nothing is committed.

## Parts

- [x] [1] Install h264parse in the image and update AGENTS.md
  - `Dockerfile`: add `gstreamer1-plugins-bad-free` to the GStreamer line of the first `dnf install`, next to `gstreamer1-plugin-openh264`.
  - `AGENTS.md`, Container gotchas: update the "GTK 4.24 links GStreamer itself" and "AppImage and H.264" entries as described in Decision; keep the untested notes on `pulsesrc`, `pipewiresrc` and libpulse.
  - Done when `make build` succeeds, `gst-inspect-1.0 h264parse` finds the element in the container, and `make fmt && make fast-check` is clean.
