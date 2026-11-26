# Resource usage

The numbers in the main README come from `scripts/measure-usage.sh`, run on the same machine, with
the same account, window size and track, one app at a time. Each scenario has a screenshot of the
app beside the script's output.

## Running it

Start one version, set up the scenario, wait a few seconds, then run:

```bash
scripts/measure-usage.sh sone-gpui 10
```

For the Tauri version the process is called `sone`; its WebKit processes are its children and are
counted with it:

```bash
scripts/measure-usage.sh sone 10
```

The script prints CPU as a percentage of one core averaged over the given seconds (the same unit
`top` shows), memory as the PSS of the whole process tree, and GPU memory from the kernel's DRM
fdinfo or, on the proprietary NVIDIA driver, from `nvidia-smi`.

## Scenarios

1. Home page, idle, nothing playing.
2. Home page, a track playing.
3. A playlist page with the playing track's animated indicator in view.
4. The now-playing panel open on the queue, a track playing.
5. The now-playing panel open on the lyrics, a track playing.
6. The full-screen player, a track playing.
7. Paused, any page.

## Screenshots

| Scenario | Tauri | Native |
|---|---|---|
| 1 | | |
| 2 | | |
| 3 | | |
| 4 | | |
| 5 | | |
| 6 | | |
| 7 | | |
