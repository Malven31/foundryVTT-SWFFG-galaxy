![](https://img.shields.io/badge/Foundry-v12-informational)

# SWFFG Galaxy Map

A Foundry VTT module for the [Star Wars FFG system](https://github.com/StarWarsFoundryVTT/StarWarsFFG): a galaxy scene where the GM keeps the whole galaxy and each player sees what their character knows. Every system opens on its star, planets, moons and belts, drawn by a procedural generator that runs in the browser (WebAssembly), with game data the GM can fine-tune.

> Work in progress. See [docs/DESIGN.md](docs/DESIGN.md) for the design and the build order.

## Data you bring

The module ships no Lucasfilm material. To fill the galaxy, the GM downloads, for their own use:

- the official galaxy map and the "Appendix of Star Systems" PDF from [The Star Wars Galaxy](https://www.starwars.com/star-wars-galaxy-map) page on StarWars.com;
- optionally, `planets.json` from [parzivail/SWGalacticMap](https://github.com/parzivail/SWGalacticMap) (extra details for Legends systems).

and imports them in Foundry.

This module is a fan project. It is not affiliated with, endorsed or sponsored by Lucasfilm Ltd., Disney or Fantasy Flight Games. Star Wars and related names are trademarks of Lucasfilm Ltd.

## Repository

- `module/`: the Foundry module (`swffg-galaxy`).
  - `editor/`: the star system editor.
  - `scripts/`: the galaxy.
  - `wasm/`: the generator built for the browser (not committed; see below).
- `rust/`: the generator (Rust). `spacegen`, its command line, is a development and test tool; see [rust/README.md](rust/README.md).
- `tools/build-wasm.ps1`: builds the generator into `module/wasm/`.

## Development

Requirements: Rust (stable), `rustup target add wasm32-unknown-unknown`, and `cargo install wasm-bindgen-cli --version 0.2.130` (the version pinned in `rust/wasm/Cargo.toml`).

```powershell
tools/build-wasm.ps1
# Link the module into Foundry's data folder (once):
New-Item -ItemType Junction -Path "$env:LOCALAPPDATA\FoundryVTT\Data\modules\swffg-galaxy" -Target "$PWD\module"
```

Reload Foundry after a build to pick up the new generator.

## Releases

Publishing a GitHub release (tag `v1.2.3`) runs `.github/workflows/main.yml`: it builds the generator, writes the version and URLs into `module.json`, and attaches `module.json` and `module.zip` to the release. Install with the manifest URL `https://github.com/Malven31/foundryVTT-SWFFG-galaxy/releases/latest/download/module.json`.

## Licence

MIT for the code (see [LICENSE](LICENSE)).
