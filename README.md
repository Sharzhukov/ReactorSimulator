# KRONOS-IV Reactor Simulator

A desktop 3D reactor and power-plant simulation written in Rust with Bevy. The project combines an interactive control room, a reactor-core view, plant systems, configurable scenarios, local saves, and procedurally generated audio.

> **Educational software only.** This project is a simplified simulation for learning and entertainment. It is not validated engineering software and must not be used for real plant operation, safety analysis, training, or operational decisions.

## Features

- Three camera modes: control room, reactor core, and exterior plant.
- Interactive SCADA-style controls and 3D picking.
- Simplified reactor kinetics, thermal-hydraulic, turbine, and electrical-system models.
- Scenario controls, local save/load, and audio settings.
- Procedural audio; no external audio assets are required.

The model is illustrative. Its equations, parameters, and visualizations do not represent a qualified plant model. Values and behavior may be incomplete or inaccurate.

## Requirements

- A current stable Rust toolchain from [rustup](https://rustup.rs/) and Cargo.
  The project uses Rust edition 2021 and checks in a dependency lockfile.
- A desktop with graphics drivers compatible with Bevy 0.14; the app opens
  a native window and is not a headless service. Sound requires a working
  audio output device.
- On Linux, the default window backend is X11. A Wayland desktop needs XWayland.
- Linux also needs system build dependencies. Follow [Bevy 0.14's distribution-specific guide](https://github.com/bevyengine/bevy/blob/v0.14.2/docs/linux_dependencies.md).
  On Debian or Ubuntu, install at least the following:

  ```sh
  sudo apt install build-essential pkg-config libx11-dev libasound2-dev libudev-dev
  ```

  A Cargo error about missing `alsa.pc` usually means the ALSA development
  package is missing, rather than a problem in the project's Rust source.
- On macOS, install the Xcode command line tools. On Windows, use the Rust
  MSVC toolchain and Visual Studio Build Tools with **Desktop development with C++**.

## Run

Clone the repository and launch from its directory:

```sh
git clone https://github.com/Sharzhukov/ReactorSimulator.git
cd ReactorSimulator
cargo run --locked
```

Use `cargo run --release --locked` to build and launch an optimized executable,
or `cargo build --release --locked` to build it without opening a window. The
first build can take a while because it also compiles Bevy and its dependencies.

## Controls

| Key / input | Action |
|---|---|
| `1`, `2`, `3` | Switch between control room, core, and exterior views |
| Right or middle mouse button + drag | Orbit the camera |
| Mouse wheel | Zoom |
| `W`, `A`, `S`, `D`, `Q`, `E` | Move the camera focus |
| Left-click on interactive 3D objects | Interact with controls or select a fuel assembly |
| `Tab` | Toggle side panels |
| `Space` | Pause or resume the simulation |
| `Backspace` | Trigger emergency shutdown in the simulation |
| `F5` / `F9` | Save / load simulation state |

## Configuration and saves

Runtime settings and saves are stored in `config/settings.json` and `saves/` under the source directory used for the build. They do not follow the executable when it is moved. Git ignores these user-specific files. When settings are missing, the application starts with defaults.

## Development

```sh
cargo check --locked
cargo test --locked
```

The source is organized by subsystem under `src/`: physics, scenarios, persistence, audio, interface, and 3D scene setup.

## License

This project is distributed under the GNU General Public License v3.0 only. See [LICENSE](LICENSE).
