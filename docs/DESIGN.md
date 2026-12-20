# SWFFG Galaxy Map — design

Decisions taken before implementation (December 2026). "GM" is the game master; "player" is a Foundry user without GM rights.

## Goal

A Foundry VTT module for the Star Wars FFG system: one galaxy scene where the GM keeps the whole known galaxy, and each player only sees what their character knows. Clicking a known system opens it: its star, planets, moons and belts, drawn by the generator, plus game data. The GM fine-tunes important systems to match the lore as the campaign goes.

## Packaging

- One repository, one module (`swffg-galaxy`, title "SWFFG Galaxy Map"). The former `rust-space-system-generator` repository and its Foundry module (`space-system-generator`) are merged in:
  - `rust/`: the generator (library, `spacegen` CLI used as a development tool, `wasm/` crate).
  - `module/`: the Foundry module. `Data/modules/swffg-galaxy` is a junction to this folder.
  - `tools/build-wasm.ps1`: builds the WebAssembly into `module/wasm/` (not committed).
- Releases: the GitHub workflow builds the WebAssembly (pinned `wasm-bindgen`) and packages `module/`.
- Foundry v12 only (the system, starwarsffg 1.910, is v12 only). Requires the `starwarsffg` system. Interface in French and English.
- Public module: it ships **no Lucasfilm content**. No map image, no list of systems. The GM downloads the official map and the "Appendix of Star Systems" PDF from StarWars.com for their own use and imports them. The module never downloads from Disney servers (Disney Terms of Use: personal non-commercial use, no redistribution, no derivative works, no extraction by script).
  - One exception, the user's decision (2026-12-20): `module/data/positions.json`, the positions of the systems labelled on the official map, measured once on it and checked by hand (ids and coordinates only, no names, no image).
- Commits: made locally by Claude after each step; the user pushes.

## Data sources

- Base list: the official appendix PDF (© 2023 Lucasfilm, 6,757 systems: name, sector, region, grid square). Parsed in Foundry with the bundled PDF.js. Grid: letters C–W (columns), numbers 1–21 (rows), one square = 5,000 light-years. An asterisk marks a political entity outside the Republic/Empire.
- Enrichment, when the name matches: [parzivail/SWGalacticMap](https://github.com/parzivail/SWGalacticMap) `planets.json` (Legends, no licence, supplied by the GM): suns, moons, orbit slot, diameter, gravity, position inside the square. Same grid convention as the appendix (letters are columns), so its positions apply as they are; placeholder values (24 h days of 365 days, 0 moons and 0 orbit slot together) are dropped.
- Official positions (import generation 4): the 770 systems labelled on the 2025 official map take their dot's position from `module/data/positions.json` (`{about, systems: {id: [x, y]}}`, grid squares from the top-left of column A, row 1). SWGalacticMap (older maps) put only about 6 in 10 of them on their official dot (Haruun Kal, Yavin, Nal Hutta, Jakku, Mon Cala, Geonosis were off), and had no position for 127.
  - Measured with scratch tools, not shipped: the map's labels read by OCR (Windows OCR, several passes), its dots found by colour contrast, each label paired with the dot beside it (the map's placement rule), then every sheet of the map checked by eye; 203 positions set by hand (clusters, white dots of the Unknown Regions and Wild Space, labels the OCR missed).
  - Names follow the appendix: the map's "Mimban" is the appendix's Circarpous system. Cusver lies in L-12 on the map, M-12 in the appendix; the map's position is kept.
  - Official positions are never moved by the route alignment or the sector grouping, and are flagged `o`. A GM-moved system keeps the GM's position.
- Positions inside a grid square, for the other systems: the appendix gives only the square, where up to 13 sectors meet (median 5). Sectors never overlap (every sector's squares touch each other in the appendix), so the systems of a sector are grouped together (`groupBySector` in `galaxy/build.js`):
  - Kept as they are: GM-moved systems, official positions, the systems of the major routes, and the famous ones (common knowledge, famous list, `lore.json`) with a SWGalacticMap position. SWGalacticMap's other positions are not used: measured on the appendix, they ignore sectors (same-sector share of the 6 nearest neighbours 0.31, 0.30 with sectors shuffled within squares; 447 of 486 sectors in pieces).
  - Each square is split among its sectors, each part sized for its number of systems and lying toward the same sector's parts in the neighbouring squares and around its anchored systems, so a sector spreads over its squares in one piece; the other systems are placed in their sector's part. Result: same-sector share 0.61, 101 sectors still in pieces (often a sector squeezed between two others in a crowded square).
  - SWGalacticMap gives every planet of a system the system's position, main world first (Corellia, Duro, Drall, Selonia…): when the appendix lists several of them as systems, only the first one listed takes the position.
  - The GM can drag systems in a "drag mode" (toggle), with the official map as a GM-only reference tile.
- No random filler systems for now (only the 6,757 canon ones); filler may come later.
- Hyperspace routes: the five major routes (Perlemian, Corellian Run, Corellian Trade Spine, Rimma, Hydian Way) entered by hand from the official map, and the thinner lanes of the same map (routes.json version 2, each lane `v: 2`). GM homebrew on top.
  - Shipped in `module/data/routes.json` as ordered lists of system IDs only (no traced coordinates); systems the appendix does not list (The Wheel, Minos Cluster…) are left out. Names are translated in the interface (`RouteNames`; French names from the French rulebooks, "Course Corellienne" not found in them).
  - Lanes (2026-12-20, the user's request): traced from the official map once, with scratchpad tools that are not shipped. The thin white lines were followed between the 770 measured dots, every grid area of the map was then checked by eye against the trace (lines added, false ones dropped, lines meeting a major route joined to its nearest stop), and lines running along a major route were left to it. The traced lines were then chained into lanes, running straight through junctions. The result: 99 lanes, about 350 stops. The map names none of them: 30 lanes take a name from Wookieepedia (CC BY-SA, credited in `routes.json`) where a documented hyperlane matches their stops (a lane is split where only part of it is named; parts of one named lane that meet are joined), otherwise they are named after their ends ("Voie de Teth à Circumtore"), the outermost ends a player has located. No French name was found for any of them, so their names stay in English. The Byss Run (Byss to Empress Teta) is an Imperial secret: shipped, but not part of the common knowledge. Only lanes with a name of their own carry names along the line (a short one once); the others show it on hover. A route's name goes in the middle of the longest stretch between two stops near its place, never on a stop, and shows only where it covers no system or sector name, fading in and out like them. Drawn thinner and soft white, like the published map; the GM's routes stay light blue. Stored with `shipped: 1`; a GM who renames one makes it their own.
  - A galaxy that got an older version of the shipped routes (`routesShipped`, the version) gets the newer ones once, from the active GM's client; routes of older versions the GM deleted stay deleted. Players who had the shipped common knowledge then learn the new lanes and the systems along them.
  - At import, the systems of the major routes line up on them: a system without a trusted position goes on the straight line between the nearest trusted ones, spaced as their guessed positions were, and kept inside its own square. SWGalacticMap positions are trusted unless they make a route double back (a turn sharper than 100°): the worst is then treated as a guess too, one at a time, until no route does. Route ends, junctions (systems on two routes), GM-moved systems and official positions always stay. Systems that keep their SWGalacticMap position are flagged `p`. With the official positions, 112 of the 116 route stops sit on their official dot, and no route doubles back.
  - Drawn as a smooth line (centripetal Catmull–Rom) through their systems, names along the line when zoomed in. The GM edits a route by clicking systems on the map (route editor), and draws homebrew routes the same way; major routes keep their name, and every shipped route can be restored as shipped.
- Sector borders: computed from the systems of each sector (merged zones, smoothed); GM can edit and add homebrew sectors. Revealed per player like routes.
  - Computation (`galaxy/sectors.js`, in the client, cached until a system moves or changes sector): each cell of a fine raster (0.04 square) belongs to the sector of the nearest system within 0.45 square (systems without a sector claim nothing), then the edges between cells of different sectors, or between a sector and empty space, are chained, smoothed (Chaikin) and simplified.
  - The GM edits borders by changing systems: a system's sector is set in its reveal dialog; a new name makes a homebrew sector. The GM sees every border (faint where no player knows the sector); players see the sectors they know. Borders fade in when zoomed in.
- Principle: general data from official sources, GM homebrew on top.

## Generation

- One master seed per galaxy. Stable system IDs from the name (lowercase slug, plus the grid square when two systems share a name: `junction-k-9`). A system's seed derives from the master seed and its ID.
- Unrevealed systems are stored as ID, name, position, sector, region, seed. The first time a system is revealed or edited, its full generator settings and game data are **frozen** (saved, tagged with the generator version) and never regenerated.
- Canon constraints: the main planet bears the system's name; famous worlds use their planet kind (Tatooine, Hoth…); SWGalacticMap suns/moons/orbit slot are applied; two-sun rendering is added to the generator.
- Naming, as in Star Wars: only the main world bears the system's name. The other planets get generated names of their own (Tatooine's neighbors are Ohann and Adriana), now and then a numbered family of two or three neighboring planets without moons (Coruscant's Vandor-1, Vandor-2). Moons bear their planet's name and a number from the planet outward (Yavin 4 is Yavin's fourth moon). Only about three moons can be drawn under a planet, so around giants the numbers skip small moons too small to show. Names come from their own random stream: changing them never changes the rest of a system. The editor's own random systems keep "Name I, II…".
  - Survey designations, as in the appendix (AX-456, CZ-198, UR-2212-GR, OHS1782-03): a few lifeless, unsettled bodies without moons of their own were never named and keep the entry of the survey that charted them. About 4 comets in 10, a dwarf planet in 4, a planet in 20, never the main world or a numbered family; about one system in seven has one. Half the systems were charted by one survey that lists its bodies by orbit ("MWD6359-05", the fifth orbit); elsewhere each body has a code of its own ("R6-68", "SB801", "RJ-1301-VZ"), as comets always do. A station or wreck around such a body bears its code. Letters I, O and Q are left out (they read as digits). The editor's random systems: one in about seventeen is itself known by a code ("AX-456", its planets "AX-456 II"), and comets get one 4 times in 10.
- Layout of the bodies in the picture: by orbital distance, mostly evened out (`orbit.evenness` 0.7), with as much empty space before the first body and after the last as between two bodies (`orbit.ends` 1, the padding counted in): a system of two or three planets spreads them across the picture rather than one by the star and one at the edge; crowded systems keep the padding alone. Systems saved before this have neither setting and keep their layout, so their saved pictures still match the clickable bodies.
- Famous moons (table `FAMOUS_MOONS` in `rust/src/canon.rs`): Yavin 4 (jungle), Nar Shaddaa around Nal Hutta (world city), the Forest Moon of Endor and Kef Bir (Endor is a gas giant), Ohma-D'un and Rori around Naboo, Jedha around the planet NaJedha (the Jedha system's main planet is NaJedha). They take a random place among their planet's moons, in order (Yavin 4 has at most three moons before it); when the moon column runs off the picture, ordinary moons are dropped, never a famous one. They are settled and may outnumber the main world (Nar Shaddaa).
- Players who chart a system know the names of its main world and famous moons; those bodies glow in the system window. The search also finds systems by their famous moons and renamed main planets (Nar Shaddaa → Nal Hutta, NaJedha → Jedha). A few names are translated for display (`BodyNames`: Lune forestière d'Endor).
- A giant main world does not cap its moons' population (Yavin 4 can be settled). When the lore gives a population, of the main world or of famous moons, no other body of the system outnumbers the largest of them, famous moons without a figure included (Kef Bir stays below the Forest Moon of Endor). A system named after a moon (Jedha) has a main planet (NaJedha) no more populated than that moon.
- One city world (ecumenopolis: the city and world-city kinds) per system at most, in galaxy systems and the editor's random ones alike.
- Game data, generated in Rust from planet kind, temperature and seed. "Unknown" is a valid value. Era: Galactic Civil War.
  - System: grid square, region, sector, controlling faction, Imperial presence, GM notes, journal link.
  - Planet: terrain and climate, atmosphere (breathable / breath mask / toxic), gravity (light / standard / heavy), population, main species, government, spaceport quality, resources, points of interest.
  - Population: the order of magnitude of the number of inhabitants, 0 none, 1 dozens, 2 hundreds, 3 thousands … 6 millions … 9 billions … 12 a trillion or more. City worlds hold tens of billions to trillions, industrial worlds hundreds of millions to tens of billions; other worlds follow the share of their land their city lights cover (a fully lit terran world billions, a few lit spots thousands to millions), an order and a half less on harsh worlds, give or take one order. Data version 2 (`data.v`); data saved before (0 none … 5 trillions) is converted when read.
  - The main world is the system's population center: thousands at least (giants: sometimes stations), and no other body or moon of the system is more populated.
  - Government: most worlds of the Empire keep their own government; an Imperial governor rules directly about one inhabited world in six, more where the Empire holds hard.
  - Spaceport by population (landing field for hundreds, limited for thousands, standard to tens of millions, stellar to tens of billions); "Imperial class", the largest grade, only for city worlds of hundreds of billions or more. A quarter of the worlds of thousands to hundreds of millions have one grade less.
- Imperial presence (0 none, 1 light, 2 moderate, 3 heavy): region base (Core Worlds, Colonies and Deep Core 2; Inner Rim, Expansion Region, Mid Rim and Outer Rim 1; Hutt Space, Wild Space, Unknown Regions 0), +1 on a major route, +1 for billions of people, a worked valuable resource or a shipyard, −1 when there is little worth holding, then a seeded roll from the ID (−1 30 %, 0 45 %, +1 25 %). Off the major routes, a system of fewer than millions with nothing worth holding is left alone half the time. Asterisk systems and Hutt Space capped at light. Clamped 0–3; GM can override. The kind of presence (garrison, customs, ISB, patrol) may come later from the same roll.
- Lore of famous worlds (`module/data/lore.json`, by system ID): population, species, government, spaceport, climate, terrain, atmosphere, resources, points of interest, faction, Imperial presence, kind, gravity, day and year, and the same for famous moons by name. Gathered from Wookieepedia (canon first, then Legends) and the FFG sourcebooks it cites, as of the Galactic Civil War; facts only. Each value replaces the generated one; SWGalacticMap's gravity, day and year come first. A world the lore empties or settles gets its people anew unless the lore names them.
  - 121 systems in the first version (2026-12-20): the common-knowledge worlds, species homeworlds and the famous list. Where Wookieepedia was out of reach, figures come from mirrors and other wikis (Jedipedia, the HoloNet encyclopedia); a range gives its lower bound, "fewer than N" just below N. Spaceport grades are judgements from what the articles say (no source grades them).
  - Era: the Galactic Civil War, about 0–4 ABY, the state just after the Battle of Yavin where the sources date it. Populations are given before any destruction; the lore's `ruin` says how far a world was destroyed: Alderaan an asteroid field, Anaxes spread into a belt, the moon Jedha and Scarif struck by the Death Star (Jedha's Imperial presence drops to light).
- Stars out of the ordinary (`sun.kind`, `rust/src/sun.rs`), rolled from the seed apart from the rest of the system: a red giant (5 %: huge, cool, its edge a gentle curve), a white dwarf (3 %: small, white-hot, dim), a neutron star (1 %: a pulsar, its two beams sweeping out), a black hole (0.4 %, 3 % in the Deep Core: a dark shadow in a disk of glowing matter, its far side bent over the top). Never around a famous world, in a binary system, or when the main world is known to be habitable (a giant still may). The planets' room starts past what is drawn of the star (a black hole's disk). The system window names the star from "charted" on; the editor's "Kind" reshapes the star.
- Nearly empty systems: about one system in seven (`random::sparse`, from the seed) has only one or two planets, on wide orbits, sometimes with an outer belt and no main belt. Systems with lore are never emptied.
- Minor and built bodies (`rust/src/extras.rs`, drawn by `rust/src/special.rs`), added to systems that are not nearly empty, from their own seed so the rest of the system stays as it was; never past ten bodies:
  - Comet (15 %): in a wide gap of the inner two thirds, its ion tail (blue) and dust tail (curved) streaming away from the star. Named like a planet. No people.
  - Dwarf planets (30 %, two in a quarter of these): small, cratered, far out past the last planet, named like the other planets (in a stand-alone system, after the system with the next numeral). A few miners sometimes.
  - Stations and shipyards, as moons, at most two per system: a settled world with room below it (one moon at most) gets one 30 % of the time, a city or industrial world 50 %, and a third of those are shipyards. A world the lore knows for its shipyards (Kuat, Fondor) always has one. Named after their world ("Station d'Eber", "Chantiers navals de Kuat"). Thousands to hundreds of thousands live there, in a controlled climate.
  - Wreck: a warship hull broken in pieces, still smouldering, around a world with room (6 %), or around the main world when the lore knows a wreck field there (Bracca) or the world was struck (Scarif). Salvage; a few scavengers a quarter of the time.
  - These bodies are not destroyed in stages: neither the system window nor the editor offers "State" for them, and a `ruin` they carry from a former kind is ignored.
- Destruction (`rust/src/ruin.rs`, field `ruin` of a planet's or moon's look; any body with a surface, set by the lore or by the GM):
  - Intact.
  - Scarred: struck, still whole (a Death Star shot that did not go through: Jedha, Scarif). A glowing wound faces the viewer, with fissures and ash. A hundredth of the people are left; glassed wastes and a "devastated zone" are added.
  - Shattered: 7 to 10 large chunks drifting apart, still in the world's rough shape, its molten heart glowing between them.
  - Fragments: 22 to 30 smaller pieces, spread further, cooling.
  - Field: a cluster of rocks where the world was.
  - Spread: the field has spread along the orbit. A planet becomes an asteroid belt; a moon becomes a debris ring around its planet.
  - From Shattered on, nobody lives there: airless, no gravity (light while still in chunks), planetary fragments or asteroids, ores and rare metals, "remains of a destroyed world". The debris takes the world's land colors, never darker than bare rock. The moons of a destroyed planet stay.

## Storage (trusted table)

Foundry sends world documents to every client; hidden data is hidden in the interface only, and a player could read it from the console. Accepted.

- One "Galaxy" journal entry per world, created by the module and owned by the GM. Its flags hold the systems list, routes, markers and settings (about 1 MB); sectors are the systems' `s` field.
  - `routes`: `{id: {n: name, sys: [system ids], c?: color, major?: 1, shipped?: 1}}`; `routesShipped`: the version of the shipped routes the galaxy got (routes the GM deletes stay deleted).
  - `markers`: `{id: {k: kind, n: name, d?: text, sys?: system id, x?, y?: grid squares, img?: icon, j?: journal uuid, all?: 1}}`.
  - `common`: the GM's common knowledge, a knowledge pack like a datapad's (absent: the shipped list).
- Each frozen system is a page of that journal: flags `system`, `config` (generator settings), `data` (game data), `generator`, `img`, `edited` (last edit in the generator), `notes` (GM notes); page text for the GM's lore.
  - A replacement is two updates: the old value removed (`-=`), then the new one. The first carries the `swffgGalaxyQuiet` option, which windows ignore.
- Player knowledge: in each player's User flags (players may update their own, so they load datapads themselves): `known` (system levels), `bodies` (body names learned), `routes`, `sectors` (sector keys, slugs of the names) and `markers`, each `{key: 1}`; `commonGiven: 1` once they had the common knowledge.
- System pictures: webp files in `worlds/<world>/galaxy/`, rendered once by the GM's client when the system is first revealed. GM previews of unseen systems are rendered live and not saved.
- Export / import of the whole galaxy as JSON (backup, moving to another world), from the galaxy manager: `{format: 'swffg-galaxy-backup', version: 1, module, world, savedAt, galaxy (the entry's flags), pages: [{name, text, flags}], knowledge?: {[user name]: {known, bodies, routes, sectors, markers, commonGiven}}}`.
  - Loading replaces the galaxy and its system pages; with knowledge, players are matched by name. Picture paths are kept only in the world they were saved in; elsewhere the active GM's client draws them again.

## Knowledge and reveal

- Per player. The GM can reveal to all players at once. Ship knowledge (navigation computer) comes later.
- Levels per player and system: **unknown** (not shown), **located** (dot and name), **charted** (system window with bodies, names hidden until visited or revealed), **detailed** (names, game data, lore; per body). GM notes are never shown to players.
- Crew of a ship = every player with at least Observer permission on its vehicle actor.
- Datapads: SWFFG gear items carrying systems (with level), routes, markers and the borders of their systems' sectors (body names later). On a character or in a ship's cargo, anyone with Observer permission on the item (inherited from its actor) can load it into their own map, from the item sheet. Loading never lowers knowledge.
  - The GM makes a gear item a datapad with the "Datapad" button of its sheet's title bar, and fills it in the datapad editor: name search, picking on the galaxy map, a whole sector, or what a player knows. Stored in the item's flags: `datapad = {sys: [[id, level]], routes: [ids], markers: [ids], sectors: 1}`.
- A system's reveal dialog (GM) also sets who knows its sector's borders and each route through it, and the system's sector.
- Common knowledge: a knowledge pack (the shape of a datapad's): at first the shipped list, what spacers, smugglers and would-be rebels know around the Battle of Yavin, without Imperial or Jedi secrets (about 90 systems located for everyone, 20 hubs charted with names, every shipped route but the Byss Run, and `routeSystems`: the 320 or so systems on the lanes or within 0.12 grid squares of them, located, secrets such as Byss, Eadu, Endor or Crait left out even when a known lane passes them). Systems known only from `routeSystems` rank after the famous for labels. The list's `famous` systems (Dagobah, Byss, Exegol…) are known to nobody at first, but the GM's map labels them early like the common ones. The GM edits it in the same editor as datapads (from the galaxy manager), and can go back to the shipped list. The active GM's client gives it to every new player (on creation, and at start to players without `commonGiven`); "Give to all players" gives it again. It only raises. Its order marks "important" systems for labels.
- GM tools:
  - Bulk reveal (galaxy manager, or the galaxy controls): a region, a sector, a route, or every system within a distance of one (5,000 light-years per grid square); a level, or "unknown" to make them forget; chosen players; only raising by default; with a route or a sector, its route or borders too. Charting more than 50 unsaved systems asks first, with the time the pictures will take (about 4 s each).
  - "Known by" panel in each system window: every player's level, to change.
  - "View as a player" (galaxy controls, this client only): the map, the ships' name plates and the system windows show what one player sees, with a banner to go back. Foundry still shows the GM hidden tokens.

## Galaxy scene

- Background: an original spiral galaxy rendered by the generator (shippable), official orientation. Regions and sectors are drawn by the module from the imported data, not baked in the image.
- Scale: one galaxy grid square = 500 px; Foundry grid = 100 px = 1,000 light-years, gridless (hidden; the module draws the C–W / 1–21 grid and its labels). Background 4096 px stretched to the scene. Ship tokens default to 0.5 × 0.5 units.
  - Gridless, because Foundry snaps dropped and dragged tokens to a square grid: up to 70 px off, enough to miss a system when zoomed in. Galaxy scenes made with a square grid are made gridless by the active GM's client at start.
  - A ship token with no name plate gets one on hover: it tells where the ship is.
- Labels by zoom level: important systems first, all labels when zoomed in. Sectors as faint labels when zoomed in.
  - A label that would overlap another stays hidden; once shown, it keeps its side of the dot (right, else left) and only needs most of its room to stay, so it does not jump while zooming.
  - Labels fade in and grow from 80 % over 200 ms, and fade out the same way. Their size grows gently with the zoom.
- Smooth zoom toward the cursor, eased over a few frames: a little slower than Foundry per wheel notch when scrolling slowly, up to four times more per notch when scrolling fast (speed measured over the last 300 ms). A client setting scales it; pressing a mouse button stops it.
- Tokens: ships and enemies are normal Foundry tokens (enemies use the usual "hidden" toggle). A token dropped near a system snaps to the top right of its dot and counts as being in that system; a token away from every system is "in deep space / hyperspace".
- Travel: display only. The GM moves ships; no course plotting for now.

## System window

- Clicking a known system opens a window: the system picture, clickable bodies, game data, markers, and the ships present (players only see tokens they may see).
  - The picture is fitted and centered in its view every time the window opens (a picture that fails to load is drawn again). The wheel zooms toward the cursor, a drag pans, a double-click or the corner button fits it again. Clicking the selected body again, or empty space, deselects it: the panel keeps the system's data.
  - Hovering a hyperspace route on the galaxy map shows its name and ends.
  - Located: the system's place only. Charted: the picture (2088 × 1440, half the editor's size) and every body, unnamed except the main world, with its planet kind. Detailed: all names, the game data of each body and the system's faction and Imperial presence. The GM sees everything and whether the system is saved yet.
  - Pictures are saved by the active GM's client when a system is frozen; before that, each client draws it live.
  - While a picture is drawn, it comes in stages, swapped in place: 1/8, 1/4 and 1/2 of its size first (ahead in the render queue), then the full picture; "Refining…" shows until then. Seen from afar, the first stage is enough; it shows in about 0.4 s, the full picture in about 4.5 s.
  - Players at "detailed" also read the system's lore (its page's text).
- A ship arriving in a system appears at the top-right corner of the picture (hyperspace arrival point). Only the GM moves it, next to a planet, moon or belt; it snaps to that body ("orbiting Ohann") and stands at its lower right, ships side by side. The crew then learns that body's name, shown in the window and on the galaxy map ("Tatooine — orbiting Ohann").
  - Crew: every player with at least Observer permission on the token's actor.
  - Stored on the token (flags `system`, `orbit`, `orbitKind`, `orbitName`); learned bodies in each user's flags (`bodies.<system>`). A learned body is named and glows like a famous one, even below "detailed".
  - Players who don't know the body read "orbiting a planet / a moon".
- When the GM drops the party ship on a system, its crew gets the system at "charted" (setting to turn this off).
- The ship token's name plate shows where it is ("Tatooine — orbiting Ohann", "Deep space"), as the viewing player knows it.
- The GM can turn a system into a full Foundry scene for an encounter ("Create scene"): the full-size picture without names, gridless, with the system's settings in its flags.
- Fine-tuning, from the system window's header (GM; a system not saved yet is saved first):
  - "Edit" opens the generator editor on the frozen settings; "Save to the galaxy" (File menu, Ctrl+S) writes them back and redraws the picture. The game data follows: a body that keeps its type and name keeps its data, and the system keeps its faction and Imperial presence.
  - "Data": a form for the system's faction, Imperial presence and GM notes, and the selected body's data.
  - "State", in the selected body's panel: its destruction stage (also in the editor, "Destruction"). A body whose stage changes takes the data of its new stage; its moons keep theirs. Players read the stage under the body's kind ("Formerly: crystal world").
  - "Lore": the page's text, in Foundry's page editor.

## Markers

Module markers (not Foundry notes), on a system or anywhere: objective, waypoint, danger, rumour or custom icon; visible to chosen players; optional journal link; also listed in the system window.

- The GM's "Markers" tool: a click on a system places a marker on it (it follows the system), a click elsewhere places a free one; dragging moves one. Ctrl + right-click a marker, or click it with the tool, to edit it. "New marker" in a system window adds one there.
- A marker is a tinted disc with its kind's icon, above left of its system's dot. Hovering shows its name, kind, text and (GM) who sees it. A player's click opens its linked journal, if they may see that journal.
- Visible to all players, or to the chosen ones (`markers` in their User flags; datapads can carry markers too).

## Build order

1. Import (appendix + SWGalacticMap), generated background, galaxy layer (dots, labels, grid), per-player reveal, drag mode.
2. System window: rendering, freezing on reveal, game data.
3. Ships: tokens, positions inside systems, naming, arrival reveal.
4. Datapads, markers, routes, sectors.
5. GM tools: common knowledge, bulk reveal, fine-tuning editor, "view as player", JSON export; pictures in stages.

Later: player notes on systems, ship navigation knowledge, course plotting and astrogation, filler systems.
