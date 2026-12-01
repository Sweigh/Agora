# Agora theme artwork: sources and licences

All artwork in this folder comes from the public domain or CC0 sources below.
It was cropped, cleaned (paper removed), tinted and scaled by
`tools/theme-assets/build_assets.py`; no other artwork is used.

## Engraved ornament (public domain)

`frieze-key@2x.png`, `frieze-key-v@2x.png` (the same band, upright), `egg-dart@2x.png`,
`palmette@2x.png`

- Source: Alexander Speltz, *Styles of Ornament, exhibited in designs, and
  arranged in historical order*, English edition 1910, "Greek Ornament",
  Plate 21 (page 52).
  - Greek key: the plate's border
  - Egg-and-dart: fig. 2
  - Antefix palmette: fig. 11
  - (`build_assets.py` can also cut fig. 1's Ionic capital and fluted shaft and
    fig. 4's base; they are not currently used.)
- Scan: Internet Archive Book Images, via Wikimedia Commons:
  https://commons.wikimedia.org/wiki/File:Styles_of_ornament,_exhibited_in_designs,_and_arranged_in_historical_order,_with_descriptive_text._A_handbook_for_architects,_designers,_painters,_sculptors,_wood-carvers,_chasers,_modellers,_(14764835102).jpg
  (Flickr: https://www.flickr.com/photos/internetarchivebookimages/14764835102/ ;
  book: https://archive.org/details/stylesofornament00spel)
- Licence: "No known copyright restrictions" (Flickr Commons). The book was
  published in 1910 and its author died in 1925, so it is in the public domain.

## From Agora's own logo

`logo-medallion@2x.png`, `hourglass@2x.png`

- Source: Agora's logo, the project's own artwork: `public/splash.png` (medallion)
  and `src-tauri/icons/icon.ico` (the winged hourglass, i.e. the taskbar icon).
- Built by `tools/theme-assets/build_logo_assets.py`. The medallion is the whole
  logo, small (the nav's Settings icon). The winged hourglass is used in its own
  colours, to the right of "AGORA" in the title bar.

## Granite grain (CC0)

`granite-grain.webp`

- Source: ambientCG, **Granite001A** (colour map, 1K), https://ambientcg.com/a/Granite001A
- Licence: CC0 1.0 Universal, https://docs.ambientcg.com/license/
- Processing: only the light/dark speckle is kept, as a transparent overlay (512 × 512, seamless).

## Stone (CC0)

`stone.jpg`

- Source: ambientCG, **Marble016** (colour map, 2K), https://ambientcg.com/a/Marble016
- Licence: CC0 1.0 Universal (public domain dedication), https://docs.ambientcg.com/license/
- Processing: darkened, warmed (gold veins), resized to 1600 × 1600.
