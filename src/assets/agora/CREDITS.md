# Agora theme artwork: sources and licences

All artwork in this folder comes from the public domain sources or Agora's own
logo below; no other artwork is used. (The Classic theme's marble, granite,
egg-and-dart and palmette art, all public domain / CC0, was removed with that
theme on Dec 4 2026.)

## Engraved ornament (public domain)

`frieze-key@2x.png` (the Greek key hairline under the title bar). Cropped,
cleaned (paper removed), tinted and scaled by `tools/theme-assets/build_assets.py`.

- Source: Alexander Speltz, *Styles of Ornament, exhibited in designs, and
  arranged in historical order*, English edition 1910, "Greek Ornament",
  Plate 21 (page 52).
  - Greek key: the plate's border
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

## Agora Light version (derived, same licence)

`frieze-key-ink@2x.png`

Built from `frieze-key@2x.png` by `tools/theme-assets/build_light_assets.py`
(Pillow only): the same shape re-inked in deep bronze. No new sources.
