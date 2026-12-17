# Needs

Create a Star System generator for Star Wars FFG RPG System.

## User needs

I'd like this repository to be a Rust Space Sector generator.

It needs to match the Eriadu_space_system.webp image style.

The tool must generate webp images.

- Planets and Moons, that then get used in Sectors
  - Texture should use Equirectangular procedural generation
  - Should have many parameters, inspired from PlanetMaker (not that much)
- Asteroids, that then get used in Sectors
- Nebulas, that then get used in Sectors
- Sectors, with a sun, and cartography lines to represent their spacing and orbits

Everything should be parametrisable, and generation should be fast and optimized.

## UI

I'd like a UI to be able to create, modify, randomize, generate and export systems.

The UI need to be flexible, the drawing fast and not laggy.

What the tool must allow :

- Create a system, save it, load it, randomize it, generate from scratch.
- Move, reorder bodies in it, and change settings on them.
- Planets need to be customizable, presetable, randomizable. Moon too.
  - On planet or body edition, a zoomed planet must appear, so that planet is central to modification. Then, when validated, we go back to the system view. Transition must be smooth and elegant.
- Global system settings should lead to global modification, without impacting individual bodies.
- Lightweight, deployable in a tool for FoundryVTT, to be used directly inside it.
