# Notices

Quartz is free software under the GNU General Public License, version 3 (`LICENSE`).

Thanks to those whose ideas it's built on:

- neosoft-zebar by blaiyz (https://github.com/blaiyz/neosoft-zebar), a fork of neobrutal-zebar by Adrian Karlén: the bar, its
  looks and most of its features.
- Zebar and GlazeWM by glzr.io (https://github.com/glzr-io): what neosoft runs in, and the window manager Quartz works with.
- Smooth by fursonek (https://github.com/fursonek/smooth): the glass, the flyouts' look and much of what's still to come.

What's from where:

- The colour presets in `crates/core/src/presets.rs`, and the behaviour of the equalizer and of the music check, come from
  neosoft-zebar (MIT, `assets/neosoft-LICENSE.txt`), a fork of neobrutal-zebar.
- The colour palettes in `crates/core/src/palettes.rs` come from neosoft-zebar's `src/themes` (same licence).
- Auto tiling (`crates/core/src/tiling`: the layouts, the model of GlazeWM's tree, and the way from one to the other) is
  written after neosoft-zebar's `src/lib/tiling` (same licence), whose model of the tree follows GlazeWM's source (GPL-3.0).
- The Figtree font in `assets/figtree.woff2` is under the SIL Open Font License (`assets/figtree-LICENSE.txt`).
- No code comes from Zebar, GlazeWM or Smooth.
