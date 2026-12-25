# Receiver test fixture

`receiver_2s.ts` is a 2-second MPEG-TS test stream with:

- H.264 video: 320x180, 30 fps, yuv420p
- AAC audio: 48 kHz, mono, 96 kbit/s

It contains only synthetic video (`testsrc`) and a 440 Hz sine tone (`sine`)
generated with FFmpeg:

```bash
ffmpeg -hide_banner -loglevel error \
  -f lavfi -i testsrc=size=320x180:rate=30 \
  -f lavfi -i sine=frequency=440:sample_rate=48000 \
  -t 2 -c:v libx264 -preset ultrafast -tune zerolatency -pix_fmt yuv420p -g 30 \
  -c:a aac -b:a 96k -ac 1 \
  -f mpegts receiver_2s.ts
```

The file size is a multiple of 188 bytes (the MPEG-TS packet size).
