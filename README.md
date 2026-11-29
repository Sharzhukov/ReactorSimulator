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

- Rust toolchain with Cargo (edition 2021).
- A graphics environment supported by Bevy 0.14 and a working audio output device for sound.

## Run

Clone the repository and launch from its directory:

```sh
git clone https://github.com/Sharzhukov/ReactorSimulator.git
cd ReactorSimulator
cargo run
```

Build a release version with:

```sh
cargo run --release
```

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

Runtime settings are stored locally in `config/settings.json`; simulation saves are stored under `saves/`. These user-specific files are ignored by Git. If settings are missing, the application creates or loads defaults through its persistence layer.

## Development

```sh
cargo check
cargo test
```

The source is organized by subsystem under `src/`: physics, scenarios, persistence, audio, interface, and 3D scene setup.

## License

This project is distributed under the GNU General Public License v3.0 only. See [LICENSE](LICENSE).
