# Kostya's Voice Parser — runtime packages

Large binary packages that Kostya's Voice Parser downloads on demand instead of shipping them in the installer.
Files are published as release assets; the application checks each download against a SHA-256 hash built into it.

| Release | Asset | Contents |
|---|---|---|
| `whisper-1.9.6-cpu` | `whisper-cpu-1.9.6-x64.7z` | whisper.cpp 1.9.6 `whisper-server` for the processor (Windows x64) with the Microsoft Visual C++ runtime, and the Silero VAD model; used to build the installer |
| `whisper-1.9.6-cu124` | `whisper-cuda-1.9.6-cu124-x64.7z` | whisper.cpp 1.9.6 `whisper-server` built with CUDA 12.4 for NVIDIA GPUs (Windows x64), with the CUDA runtime libraries and the Microsoft Visual C++ runtime |
| `tinyasr-server-1.0.0` | `tinyasr-server-x64.7z` | `tinyasr-server` for the processor (Windows x64) and the Silero VAD model; used to build the installer. `tinyasr-server-source.tar.gz` is its complete source |

The CUDA package unpacks to `Release\whisper-server.exe` and its DLLs; the application installs it into `<program folder>\data\whisper-cuda`.

## tinyasr-server

[`tinyasr-server/`](tinyasr-server) is a small local speech recognition server for the [tinyasr](https://github.com/dkaraush/tinyasr) models published by Telegram.
It takes the same request as whisper.cpp `whisper-server`: `POST /inference` with a 16 kHz mono WAV in the form field `file` and optional rare words in `prompt`.

```
tinyasr-server -m ka-hy.tzf -vm silero_vad.onnx -l hy [-t 4] [--host 127.0.0.1] [--port 8178]
```

Build: `cargo build --release` in `tinyasr-server/`. Licence: GPL-3.0-or-later (the licence of tinyasr), see [`tinyasr-server/LICENSE`](tinyasr-server/LICENSE).
The models are downloaded from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR) (GPL-3.0, trained on YODAS v3, CC BY 3.0).

Third-party components keep their licences: whisper.cpp and ggml (MIT), NVIDIA CUDA runtime libraries (NVIDIA CUDA EULA, redistributable files), Microsoft Visual C++ runtime (redistributable), Silero VAD (MIT).
