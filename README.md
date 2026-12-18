# Kostya's Voice Parser — runtime packages

Large binary packages that Kostya's Voice Parser downloads on demand instead of shipping them in the installer.
Files are published as release assets; the application checks each download against a SHA-256 hash built into it.

| Release | Asset | Contents |
|---|---|---|
| `whisper-1.9.6-cpu` | `whisper-cpu-1.9.6-x64.7z` | whisper.cpp 1.9.6 `whisper-server` for the processor (Windows x64) with the Microsoft Visual C++ runtime, and the Silero VAD model; used to build the installer |
| `whisper-1.9.6-cu124` | `whisper-cuda-1.9.6-cu124-x64.7z` | whisper.cpp 1.9.6 `whisper-server` built with CUDA 12.4 for NVIDIA GPUs (Windows x64), with the CUDA runtime libraries and the Microsoft Visual C++ runtime |

The CUDA package unpacks to `Release\whisper-server.exe` and its DLLs; the application installs it into `<program folder>\data\whisper-cuda`.

Third-party components keep their licences: whisper.cpp and ggml (MIT), NVIDIA CUDA runtime libraries (NVIDIA CUDA EULA, redistributable files), Microsoft Visual C++ runtime (redistributable), Silero VAD (MIT).
