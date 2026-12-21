# Changelog

All notable changes to Lumenkorn are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.2.21] – 2026-12-21

### Added
- Animal species: Settings → AI offers two larger species lists for BioCLIP 2, one for all
  continents (about 34,000 species) and one worldwide (about 100,000), downloaded from GitHub.
  Species from Europe keep their head start. After switching, photos with animals are
  identified again in the background. On 250 iNaturalist photos from outside Europe, the
  right species was named for 60 % instead of 33 %.

### Changed
- Search by content understands German queries much better. They are translated into English
  word by word as before, but now with about 1,250 common words, set phrases ("bei Nacht",
  "von innen"), inflected forms ("rotes", "Häuser") and compound words ("Frühstückstisch" →
  "breakfast table"). In a test with 30 new queries on a real catalog, 62 % of the first 12
  results fit the query instead of 40 %; English typed by hand reached 64 %.
- Map: photo clusters now use Leaflet.markercluster 2.0. A cluster can be reached with Tab and
  opened with Enter, and screen readers announce how many photos it holds.
- Updated dependencies: rusqlite 0.44 (SQLite 3.55), Svelte 5.61, Vite 8.4.2 and a few smaller
  patch releases.

## [1.2.20] – 2026-12-19

### Security
- Photos and previews may be read across origins only by Lumenkorn's own interface instead of
  any origin.
- The MCP server accepts at most 500 photo IDs per call and checks masks added by an agent like
  every other edit.
- Nextcloud: IPv6 loopback addresses count as local, and share expiry dates must be a real
  date.
- AI runtime downloads without a checksum are checked for their size, and folders inside zip
  archives are skipped when looking for a file.

### Changed
- Updated dependencies: Tauri 2.13 (with the dialog plugin 2.9), Svelte 5.60, Vite 8.4,
  ureq 3.6, zip 9.9, sha2 0.11.3 and a few smaller patch releases. Building Lumenkorn now
  needs Rust 1.94 or newer.
- Faster: the vertical blur for local adjustments (about three times), sharpening, the guided
  filter, the data handling around AI denoise, and copying settings to many photos (one query
  instead of one per photo). The GPU reuses its buffers for curves, lights and shadows.
- Messages are no longer hidden by a running progress bar, can be closed, and errors are
  announced to screen readers.
- Dialogs keep the keyboard focus inside and give it back when they close.
- Sliders accept a typed unit (such as “K” or “EV”), take fine steps with Alt and the arrow
  keys and are announced as spin buttons.
- Context menus stay on screen and scroll when they are long; scrolling inside them no longer
  closes them, and shortcuts no longer reach the photos behind an open menu.
- EXR files from HDR, panorama and focus stacking record their color space (Rec.709, D65).

### Fixed
- Failed AI downloads in Develop and Repair, dismissing the AI notice and cancelling a download
  now report errors instead of failing silently.
- Escape closes the menus for adding masks and repairs.
- White balance can no longer divide by zero with extreme settings.

## [1.2.19] – 2026-12-13

### Security
- The MCP server checks host names, batch sizes and fields more strictly, and its config file
  is created readable only by the current user.
- Nextcloud: the login only follows redirects to the same server, and share IDs are checked.
- Tighter size limits when reading XMP, video, music, EXIF, EXR and other image files, so a
  damaged or crafted file can no longer request huge amounts of memory.
- The interface checks stored settings, dragged items and links more carefully and no longer
  shows tokens in full.

### Changed
- Faster: EXIF in TIFF and RAW files is read from the start of the file first, long-running
  commands no longer block other requests, large searches by image content run in parallel,
  and AI keywords are loaded in one query instead of one per photo.
- All dialogs share one frame and are announced as dialogs to screen readers.

### Fixed
- The automatic “nightly” pre-release on GitHub was not published since the last release.

## [1.2.18] – 2026-12-08

### Added
- Develop: the histogram can switch to an **RGB parade** as in DaVinci Resolve, with red, green
  and blue side by side (left to right as in the image, brightness bottom to top). The switch
  sits below the histogram, next to the image size; Lumenkorn remembers the choice. The parade
  is only computed while it is shown.
- Resizable panes: drag the right edge of the sidebar, the left edge of the panel on the right
  and the bottom edge of the histogram or parade. Double-click resets a size, arrow keys move a
  focused edge. Develop and library info remember their own width, histogram and parade their
  own height. The histogram and parade are now drawn at the screen's real resolution.
- Portrait retouch: **Remove skin blemishes** in the Repair tab finds pimples, red spots, small
  marks and raised bumps (a light and a dark half side by side) on facial skin and removes them.
  Three levels (Gentle, Normal, Thorough) set how faint a spot may be; Thorough also searches
  textured skin and finds more, including some false hits to erase. Moles stay unless “Remove
  moles too” is on; red-brown spots such as healing pimples count as blemishes. The
  spots become a normal repair whose selection you can extend or erase with the brush and
  recompute. Faces are found with the person mask models (OWLv2, Selfie Multiclass, Face Mesh);
  eyes, brows, lips, nostrils and the hairline are left out. The spots are filled with skin
  texture from nearby and the color of their edge, without LaMa, so this works even when LaMa is
  not installed.
- Relighting: the new **Light** tab in Develop places up to eight new lights in a photo. Drag
  the light and the point it aims at on the image, and set strength (EV), distance, color
  temperature and softness; a negative distance puts the light behind the subject for rim light.
  **Existing light** darkens the photo so the new lights stand out. The first light runs the AI
  model MoGe-2 (Microsoft Research, MIT, about 141 MB, downloaded on demand) once to estimate the
  depth and orientation of every surface; the result is stored like an AI mask. Light falls off
  with distance and the angle to the surface, computed in linear light right after white balance
  and exposure, on the CPU and the GPU.
- Relighting: lights cast shadows, such as the nose onto the cheek or a head onto the wall
  behind it. A switch per light turns them off, and softness also sets the size of the light
  and so the edge of the shadow. Shadows are traced once per light on the CPU against the
  surface map at half resolution, brought to full size with a guided filter and cached, so
  moving a light only recomputes its own shadow.
- Relighting: a light's color can be any RGB color instead of a color temperature. A switch
  under “Color” chooses Temperature or RGB; RGB has sliders for red, green and blue, a hex
  field and nine color swatches. The color works like a gel in front of a white light: white
  equals 5500 K, strong colors give less light. Each light keeps both values, so switching back
  restores the temperature.

## [1.2.17] – 2026-12-07

### Security
- serde_json 1.0.157 fixes RUSTSEC-2026-0649 (a `RawValue` read from a map skipped JSON
  validation) and RUSTSEC-2026-0650 (deeply nested JSON could overflow the stack).

### Changed
- Photos deleted or moved out of the library in Explorer or Finder now leave the catalog. They
  disappear from all views right away; their ratings, keywords, faces and edits are kept for 30
  days, so a photo restored from the trash or moved back still has them. After that, the daily
  cleanup removes them, but only when the source folder is reachable and the file is still gone
  (catalog migration 33).
- notify 9 for watching the source folders.

### Fixed
- The People view no longer shows faces from photos whose file was deleted outside Lumenkorn,
  and they no longer count towards a person.

## [1.2.16] – 2026-12-02

### Added
- Archiving a folder can remove duplicate files first. Of files with exactly the same content, one
  stays (the one with an edit, rating or keywords, otherwise the one with the plain name) and takes
  over the highest rating, the flag and the manual keywords of its copies; the copies go to the
  trash (or are deleted, like the originals) and leave the catalog. Files are compared byte by
  byte right before removal, and hard links or other paths to the same file never count as copies.
  The dialog shows how many copies there are, how much space they take and which file stays; the
  option can be switched off, and a folder that is already archived can be cleaned up on its own.

### Fixed
- Super resolution now runs on the graphics card when the GPU is switched on for AI (about ten
  times faster per tile on a Radeon RX 7900 XTX). The model used an operation the WebGPU runtime
  does not support, so it always ran on the processor. An installed model is converted once on
  first use, without downloading it again.
- Archiving no longer loses data in some files; these now stay as they are: animated PNG and WebP
  (only the first frame was kept), TIFFs with several pages or Photoshop layers (only the first
  page or the flattened image was kept), PNG and TIFF with a CMYK color profile (wrong colors), and
  JPEGs with more than the main image, such as motion photos with their video or Ultra HDR and
  other gain maps. A color profile that does not fit the new JPEG is left out.
- Reading an enlarged super resolution DNG at a reduced size decodes at most 16 tiles at a time
  instead of a whole row, so a crafted file can no longer request more than a gigabyte.

### Changed
- The super resolution entry in the context menu no longer has a description line, like the
  other entries.

## [1.2.15] – 2026-11-28

### Changed
- Super resolution enlarges only the crop of a cropped photo (with a small margin): the new DNG is
  twice the size of the crop, smaller and quicker to make, and photos over 50 MP can be enlarged
  when the crop is smaller (photos up to 120 MP). Crop and masks of the new photo are converted to
  the smaller image, straightening stays adjustable; with a perspective correction the whole photo
  is still enlarged. The dialog shows the size before and after for every photo.
- Archive: the compression levels are called low, medium and strong (before: high, balanced and
  small, which read the wrong way round), and the dialog estimates the size after archiving for
  each level instead of one fixed ratio.

## [1.2.14] – 2026-11-28

### Added
- Super resolution (photo context menu → “Super resolution…”), like “Enhance → Super Resolution”
  in Lightroom: doubles width and height with an AI model (2xNomosUni Compact by Philip Hofmann,
  CC BY 4.0, 2.4 MB, converted to ONNX on your machine) and saves a new lossless DNG
  (`Name-SR.dng`, 16-bit floating point) next to the original, which stays unchanged. The new photo
  takes over the edit, AI masks, rating, keywords, metadata and place; noise reduction, repairs and
  lens correction are built in, everything after them stays adjustable. The model was chosen after
  comparing seven freely licensed models on photos from seven cameras for quality and speed.
- Archive folders (folder context menu → “Archive…”): the photos of a folder and its subfolders
  are replaced with strongly compressed versions to save space. Raw files (and linear EXR from
  merging) become lossy DNG at roughly 15–40 % of their size, JPEGs are recompressed, PNG, TIFF
  and WebP become JPEG. Ratings, keywords, people, places and edits are kept, and edits look the
  same as before and can still be changed: the DNG holds the image as Lumenkorn develops it from
  the raw, together with the lens profile, camera white balance and highlight protection. Every
  new file is checked before it replaces the original; files that would shrink by less than 15 %
  stay as they are. Originals go to the trash or are deleted for good. Three compression levels.
  Archived folders get a mark in the folder tree. If Lumenkorn is closed in the middle, the next
  scan finishes or undoes the swap, so a photo is never lost or listed twice.

### Changed
- Lossy DNG exports put their directories at the start of the file, so programs that only read
  the beginning find the image size and metadata.

### Fixed
- The tiles of a lossy DNG could be taken for its preview when a small preview was asked for
  (import preview of such a file).

## [1.2.13] – 2026-11-23

### Security
- cookie 0.18.3, which Tauri uses, fixes RUSTSEC-2026-0594 (private cookie nonces could repeat in
  processes that fork).

### Changed
- rusqlite 0.43 (the Rust binding for SQLite) with several memory-safety fixes. The bundled SQLite
  stays at version 3.54.1, so the catalog is not changed.

## [1.2.12] – 2026-11-22

### Added
- RAW exposure makes up for the camera's highlight protection, as darktable does since 5.4:
  Canon Auto Lighting Optimizer, Fujifilm DR200/DR400, Nikon HLG, Olympus gradation (Auto and
  Low Key) and Pentax dynamic range expansion expose up to two stops darker, and Lumenkorn now
  brightens these photos by the same amount. The setting is read from the maker notes. Fujifilm
  EXR compacts are left out: they reach DR400 through the sensor, not by exposing darker. Edits
  made with earlier versions keep their look; “Reset” switches the compensation on.

### Changed
- The Nextcloud app password is kept in the system's credential store through keyring-core
  instead of keyring 3, which pulled in unmaintained packages. Passwords saved before stay
  where they are and keep working.
- “Object” masks use Segment Anything 2.1 (Hiera Base+) instead of Segment Anything ViT-B. The
  masks are cleaner (no grid patterns or holes on soft backgrounds), and on the GPU the
  preparation of a photo takes about 0.1 s instead of 1.5 s. The new model (164 MB) is downloaded
  once via “AI”; until then “Subject” and “Sky” keep working. The old files are removed after
  the download.
- Search by content understands more German words (for example “Brautpaar”, “Burg”,
  “Spiegelung”, “Flug”, “Kirschblüte”); before, they reached the English model untranslated.
- Highlight reconstruction (“inpaint opposed”) and RCD demosaicing follow darktable 5.6. For
  Fujifilm X-Trans files, the colour correction of reconstructed highlights used the wrong
  colours before; Bayer files change only slightly where highlights are clipped. Previews of
  edited RAW files are created again once.

### Fixed
- The AI runtime (ONNX Runtime for the CPU) could not be downloaded any more: its GitHub
  repository has been unreachable since mid-November 2026. Lumenkorn now loads it from the
  official PyPI package, like the GPU build, and checks it by SHA-256. Installed runtimes keep
  working; new downloads get ONNX Runtime 1.32.0.

### Changed
- ort (the Rust binding for ONNX Runtime) 2.0.0-rc.15, which fixes several memory-safety bugs.
  Building Lumenkorn now needs Rust 1.92.
- ureq 3.5 and other compatible dependency updates.

## [1.2.11] – 2026-11-13

### Changed
- Messages like “An export is already running” no longer start with “Invalid input:”.
- After an export, noise reduction or repair, Lumenkorn hands the memory back to the system
  (before, only merging did).
- Lens correction, straightening and perspective now sample bicubically instead of bilinearly
  (as darktable does), so corrected and straightened photos stay sharper. Previews of edited RAW
  files and straightened photos are created again once.
- White balance in Kelvin is applied as a full chromatic adaptation (Bradford) instead of one
  factor per channel. Neutral grey stays the same; strong colours shift more naturally when the
  correction is large.
- RAW files load a little faster (about 20 ms less per 24 MP file): a step of the colour
  calibration that had no effect is skipped.

## [1.2.10] – 2026-11-11

### Fixed
- “Remove from library” now asks first and says that edits, snapshots, keywords, ratings and
  people of the folder are lost.
- Import: choosing another source while the card was still being read could import (and with
  “Delete afterwards” delete) other photos than the ones shown. The import now checks that the
  selection belongs to the source on screen.
- Nextcloud: uploading again no longer removes the password and expiry date of an existing link.
  “Remove files that are no longer in the project” only removes files Lumenkorn uploaded to that
  folder, and nothing while a folder of the project is not reachable. Uploads can be canceled.
- Apply edits to original: applying, restoring and deleting originals no longer run at the same
  time. Named people stay assigned when the edit crops or rotates the photo. Restoring still
  works after the folder was renamed or moved. If the app stops in the middle, the edit is never
  applied twice. Deleting rejected photos also deletes their saved originals; removing a folder
  from the library makes them visible again when the folder is added back.
- Albums and slideshows that could not be saved are no longer lost when another one is opened,
  and closing the window asks first if anything could not be saved. A saved album or slideshow
  that cannot be read is no longer replaced without asking.
- Leaving Develop while hovering over a preset no longer saves the preset preview.
- AI agents (MCP): before they change develop settings, the previous ones are kept as a snapshot.
- Setting places no longer reports success when saving failed, and the metadata editor no longer
  closes while typing when the photo list reloads.
- AI analysis and face recognition now start after downloading the models.
- In memory saver mode only one full-resolution task (export, denoise, repair, merge, apply to
  original) runs at a time.
- Deleting rejected photos says how many saved originals (from “Apply edits to original”) are
  deleted with them.
- Security: the Nextcloud login only polls the server you entered, oversized XMP sidecars and
  embedded RAW previews with implausible sizes are skipped, and Dependabot proposes new versions
  only after a week.
- Smaller fixes: snapshot errors are reported, unreadable edits are kept in a snapshot instead of
  being overwritten, slideshow videos and album PDFs no longer leave broken files behind, one
  photo the AI cannot read no longer blocks the analysis of the others.

### Changed
- The release workflow on GitHub only builds installers, without signing key and write access.
- RAW files load about twice as fast (a 33 MP Sony ARW in 0.27 instead of 0.54 seconds) when you
  open them in Develop, export them or create previews of edited photos. The result is identical.
- The first content search after a pause, the people list during face recognition, place
  suggestions and editing metadata of many photos no longer hold up the rest of the app while
  they read from the catalog.

## [1.2.9] – 2026-11-08

### Fixed
- “Check for updates now” in Settings said “Lumenkorn is up to date” when GitHub could not be
  reached, and showed nothing while it waited, sometimes for minutes. It now shows that it is
  checking, gives up after 30 seconds and says when GitHub is not reachable. The download itself
  still has no time limit.
- After closing the update prompt with “Later”, Settings now offers to install the update that was
  found, without checking again.
- The culling assistant now lets you reject photos it wanted to keep, such as the best photos of a
  series. Clicking them or pressing X in the large view did nothing before. If marking the photos
  as rejected fails, the dialog stays open instead of reporting success.

## [1.2.8] – 2026-11-08

### Added
- “Apply edits to original”, a checkbox in the export dialog, writes the edits into the JPEG, TIFF
  or PNG file itself, at full resolution and in the same format, with all metadata including the
  location (exports leave the location out). Format, quality and size do not apply then. The
  previous file is kept in an `Original` folder next to the photo, which does not show up in the
  library, and the edits go into a snapshot. The photo file is never missing along the way: the
  original is saved first, then the new file takes its place in one step. “Restore original” in
  the context menu puts the saved file back and makes the earlier edits current again. Raw files
  and DNG are left out, and AI agents cannot use it.
- A toolbar button shows how many photos in the current view have a saved original. Like rejected
  photos, these originals can be moved to the trash or deleted for good. A saved original is only
  deleted while its photo is still there.

## [1.2.7] – 2026-11-07

### Changed
- “Overwrite” in the export dialog now also replaces files that are photos in the library, for
  example earlier exports in a folder that belongs to the library. Before, such files were never
  replaced and the export quietly went to `name-2` instead. The dialog now says how many photos in
  the library would be replaced. A photo that is part of the same export is still never
  overwritten, so a RAW cannot replace its camera JPEG while that JPEG is being exported too. AI
  agents (MCP) still never overwrite photos in the library.

## [1.2.6] – 2026-11-06

### Changed
- The culling assistant now also learns from decisions made without it: photos you reject yourself, flag
  as a pick or rate with stars. It works this out in the background and only from new decisions, not from
  older flags and ratings. Because the reason is only a guess, these count for less than decisions in the
  assistant, and on their own they move a threshold only so far. Flags and ratings set by an AI agent over
  MCP do not count.

## [1.2.5] – 2026-11-06

### Fixed
- “Whole person” could mark only the skin and leave out hat, hair and clothes when the detected box cut
  through the head. Such a box now also takes in the head.

## [1.2.4] – 2026-11-05

### Changed
- Person and animal masks find their subjects far more reliably, especially on noisy photos. They now
  use the larger OWLv2 ensemble model with new limits for what counts as a find. On photos without
  an animal, “Animal” used to mark large parts of the picture on most photos and now almost never does.
  The model runs on the GPU and takes about 0.5 s instead of 1.4 s.
- The AI masks grow from about 640 MB to about 1.1 GB. After this update “Person” and “Animal” ask for
  a download of about 614 MB; all other masks and the eye check when culling keep working. The old
  model file is deleted afterwards. A custom `quellen.json` needs the new file name.
- The model needs about 3 GB of video memory. If the GPU fails while computing, it continues on the CPU,
  which takes about 1.7 s per photo, and the AI dialog names the reason.

## [1.2.3] – 2026-11-05

### Changed
- Map and place names are now off on a new installation, so nothing goes to OpenStreetMap until you
  switch them on under Settings → General. Existing installations keep their current setting.

### Fixed
- If saving the map switch fails, the switch now returns to its real state and shows a message.

## [1.2.2] – 2026-11-04

### Fixed
- Import: with “delete from the card afterwards” on, importing from a folder inside the target
  could delete the only copy of a photo: a file that already had its final name counted as its own
  verified copy. Such a file now stays.
- Import: a photo no longer counts as “already imported” when its file is gone. The badge could
  tempt you to format the card while no copy existed.
- The question about GPU support for AI never appeared on Windows, because Windows reported no
  graphics card. Lumenkorn now lists the adapters there, shows them in the settings, and also
  offers the restart when the download finished in the background.
- Slideshow: music played silently and video export with music failed without a message in the
  installed app (blocked by the app's content security policy).
- A crafted photo could end the app on every start: very small files could make the EXIF reader
  request many GB. Such blocks are now skipped.
- A PNG with a highly compressed color profile could request many GB. Extra PNG data is now capped
  at 64 MB; large images still open.
- Previews that need developing could run up to eight at a time in the library, with up to 1.5 GB
  each per RAW. They now take turns (two at a time, one with the memory saver), and waiting for
  them no longer holds up previews that are ready.
- A preview rendered while the photo was being edited could replace the newer one and stay. Such a
  result is now dropped.
- Renaming: chains of names no longer pass through hidden temporary names; only real swaps do.
  If the app is closed during a rename, it finishes first, and after a crash the next scan brings
  such a file back.
- Moving a photo from one source folder to another keeps its rating, keywords and edits. It used to
  arrive as a new photo, and the old entry stayed behind as missing.
- Develop: when saving failed and you moved on to the next photo, the edits were lost. Lumenkorn now
  tries again.
- A very large image opened at full size could end the app when it did not fit the memory. It now
  shows an error. The same goes for RAW files with absurd image sizes in their headers.
- XMP sidecars saved as “UTF-8 with BOM” (e.g. by Windows Notepad) could not be edited.
- Files that made reading slow on purpose: searching a RAW for its preview and reading a sidecar
  took quadratic time.
- Settings files are flushed to disk before they replace the old ones, also the AI, import and
  language settings, so a power failure cannot leave them empty.
- AI settings: two quick clicks could undo each other; a failed save left the switch in the wrong
  position.
- Photos found by the scan while the library was still loading at startup could stay hidden until
  the next reload.
- Turning AI off now also keeps the search index out of memory in the photo album and when culling.
- The people list stayed out of date during a long face analysis; “Finding horizon …” could stay on
  screen after moving to another photo; the Before view did not follow undone rotations.
- Old map tiles are now deleted after 30 days; the folder used to grow without limit.

### Performance
- Statistics no longer block the rest of the app while they are computed.
- Pasting settings onto many photos writes them in one go; large selections no longer slow down
  renaming, deleting rejected photos and editing metadata.
- With the catalog on a sleeping network drive, adding folders and opening the Nextcloud dialog no
  longer freeze the app.

### Changed
- Before a catalog upgrade, Lumenkorn saves a copy as `katalog.db.v<old version>.bak` in the data
  folder and keeps the last two.
- Albums and slideshows are now stored in the data folder (`dokumente`) instead of the web view's
  storage, which is small and lost work without a message when full. Existing ones move over on the
  first start, and a failed save now shows an error.

### Security
- Local releases are built without the updater key and signed afterwards, so build scripts of
  dependencies never see it. Updates must carry their signed version.

## [1.2.1] – 2026-11-01

### Added
- **Slideshow** next to the photo album button: Lumenkorn picks the best photos of a project or
  folder with the same rules as the album (sharpness, exposure, theme, no bursts or duplicates,
  spread over all days) and makes a slideshow from them. It starts with the best photo and the
  title, then crossfade, slide or hard cut, slow zoom and pan towards faces, date and place where
  a new day or place begins. Full screen and video use the photos in full resolution. Texts use
  any font, as in the photo album, with alignment, position, size, colour and bold for the
  captions, the title and single texts. Portrait photos are shown whole on a blurred copy of
  themselves. Photos can be reordered by dragging, swapped, removed, added, and get their own
  duration and text. Plays full screen; space pauses, the arrow keys skip.
- Slideshow music: add one or more MP3, M4A, WAV, FLAC or Ogg files, played one after another with
  crossfades or by place; each place can get its own songs, the others take turns. Lumenkorn finds
  the beat and changes the photo on the next suitable beat after the set duration, preferring
  strong beats and the start of a bar, and can make the slideshow end with the music.
- Slideshow map: when the next photo was taken more than 5 km away, a map flies from the previous
  place to the new one and draws the route, zoomed to the distance. It is drawn like the map page
  of the photo album from the built-in map data, so it needs no internet. Can be switched off for
  the whole slideshow or for single photos. Optionally the slideshow ends with a map of all places
  and the whole route.
- **Save as video** writes the slideshow with music as an MP4 file (H.264, H.265, AV1 or VP9 with
  AAC sound, 720p, 1080p or 1440p), encoded by Windows or the graphics card. Codecs the system
  cannot encode are greyed out.

## [1.2.0] – 2026-10-31

### Added
- Settings → AI → **Use AI features** turns all AI off, for less powerful computers. Lumenkorn
  then loads no AI runtime or models, analyzes nothing in the background and hides search by
  image content and the AI buttons in Develop. Existing keywords, people, masks, denoising and
  repairs are kept and still apply. The sky mask falls back to its color-based rules.
- Settings → General → **Memory saver** for computers with little RAM. By default it turns on by
  itself with up to 8 GB. It keeps fewer previews, full-size images, masks and prepared sources
  in memory, unloads AI models, full-size images and the search index after one minute, develops
  large images and edited thumbnails one at a time and denoises in smaller tiles on the CPU.
- If AI is on and a GPU is found, but the GPU runtime for AI is missing or AI is set to “CPU
  only”, Lumenkorn asks after the start whether to download and turn it on, also after a crash.
  “No, don’t ask again” is remembered.

### Changed
- Photo album: the photos to choose from are now a selection with three options: edited only,
  edited and JPEGs, or all. It used to be a checkbox for “edited and JPEGs” or all.

## [1.1.2] – 2026-10-29

### Fixed
- Windows: after closing, Lumenkorn could stay in the Task Manager for a long time while the GPU
  runtime shut down, and a new start then only woke the hanging process. Lumenkorn now ends right
  after saving its state.

## [1.1.1] – 2026-10-29

### Fixed
- BioCLIP 2 runs on the GPU again instead of the CPU (about ten times faster on a Radeon RX 7900
  XTX). ONNX Runtime keeps a few small shape calculations on the CPU, which used to send the whole
  model there. Models that really need CPU-only operations are remembered, so the check costs
  time only once.
- Re-checking animal keywords with BioCLIP 2 continues where it stopped after a restart instead
  of starting over.
- Closing Lumenkorn during the background analysis can no longer leave a crash marker behind, and
  a crash of a model that runs on the CPU no longer turns off the GPU runtime.

## [1.1.0] – 2026-10-29

### Changed
- With the optional BioCLIP 2 download, animal keywords now cover about 10,000 species instead of
  300: the species most observed on iNaturalist in Europe, birds worldwide, all primates, and the
  mammals, birds and reptiles of Kenya, Tanzania and South Africa. German and English names come
  from Wikidata. Species that are common in their region get a small head start, so a grey heron
  is not named as a great blue heron. The list (about 9 MB) is downloaded together with the model; if BioCLIP 2 is
  already installed, Settings → AI offers the missing file. Animal keywords of photos analysed
  before are determined again in the background. Without BioCLIP 2 the built-in list of about
  300 animals stays.
- Settings → AI: sections in a new order (subject recognition, animal recognition, people, noise
  reduction, masks); animal recognition shows how many photos it has analysed, like the others.
- Settings: the culling assistant has its own page "Cull", and the data folder moved from
  "General" to "Folders".

## [1.0.29] – 2026-10-28

### Added
- AI keywords name animals from coarse to fine, e.g. Bird → Tit → Blue tit or Insect → Beetle →
  Ladybird (about 300 animals, German and English), and stop at the level they are sure about.
  CLIP checks whether an animal is in the photo. For the species there is an optional download
  under Settings → AI: BioCLIP 2 (about 610 MB, MIT licence), which is trained on animals and
  plants and also names small birds or insects far in the frame; without it, CLIP names the
  species and often stops at "Bird". Photos analysed before get the animal keywords in the
  background; only animal keywords are replaced, everything else stays. Search by content
  understands the animal names too.
- A book icon next to projects that have a photo album; clicking it opens the album.
- People: each group shows at most 200 people per page, with page buttons beyond that.

### Changed
- Updated getrandom to 0.4 and rusqlite to 0.41 (bundled SQLite 3.54).

## [1.0.28] – 2026-10-28

### Added
- Nextcloud upload: choose between the project's exports and all of its photos as originals
  (RAWs included, rejected photos left out). The choice is remembered per project.
- Photo album: besides Instrument Sans and Lora, every font installed on the system can be used
  for captions and texts. An album whose font is missing on another computer shows it as
  "not installed" and falls back to a standard font there.
- Settings → General: a limit for the preview cache on disk (5 GB by default). Previews not
  viewed for the longest time are deleted and rendered again when needed.

### Changed
- Long sessions use less memory: the search index for "search by content" is released after
  10 minutes without use, import previews are freed when the dialog closes, and the GPU only
  reserves as much readback memory as a render needs.
- Dragging the noise reduction amount with lens correction or repairs active no longer
  re-corrects the whole photo on every step; the corrected photo and its denoised version are
  kept and only mixed.
- Re-exporting over existing files no longer scans the whole catalog for every file (new index).
- Settings files are written atomically everywhere; a damaged file is logged and kept as `.bad`
  instead of silently falling back to defaults.

## [1.0.27] – 2026-10-28

### Added
- Culling assistant (right-click a folder or project → "Aussortieren …"): suggests photos to reject. That covers the
  weaker shots of a burst (the best 3 to 5 stay, depending on its size), blurry photos, closed
  eyes, badly exposed photos and photos taken by accident. You go through the suggestions and
  borderline cases; only what you tick is flagged as rejected, nothing is deleted. Photos with
  stars, a pick flag or edits are never suggested. A strictness switch (cautious, normal, strict)
  takes effect right away. The assistant learns from your decisions, including rejections you
  take back later, and can be reset under Settings → AI.

### Fixed
- Linux: the Nextcloud app password is now kept in the keyring (Secret Service: GNOME Keyring,
  KWallet, KeePassXC) and survives logging out and restarting. Before, it was only held in the
  session's kernel keyring and you had to log in again after every restart.

## [1.0.26] – 2026-10-28

### Added
- Leave subfolders out of the library, per folder: right-click a folder → "Unterordner
  einbeziehen". The default (include subfolders) can be changed under Settings → Folders. Photos
  in excluded folders disappear from the library, but their ratings and edits are kept and come
  back when the subfolders are included again.
- Projects shared in Nextcloud show a cloud icon in the sidebar; its tooltip shows the link and a
  click opens the Nextcloud dialog.

## [1.0.25] – 2026-10-28

### Added
- Nextcloud: right-click a project → "Zu Nextcloud hochladen …" uploads the project's exported
  photos to a folder in your Nextcloud and shares it as a public link, optionally with a password
  and an expiry date. Uploading again syncs: new and changed files go up, unchanged ones are
  skipped, the link stays the same, and files no longer in the project can be removed. You connect
  under Settings → Nextcloud by logging in in the browser; Lumenkorn gets its own app password,
  kept in the Windows Credential Manager. Exports are now remembered in the catalog, so files
  exported to a fixed folder count too.

## [1.0.24] – 2026-10-28

### Added
- Perspective correction in the crop tab: vertical and horizontal sliders straighten converging
  lines, for example buildings photographed from below. Lumenkorn zooms in just enough to avoid
  empty corners, as with straightening.
- Guide lines ("Lines" next to straighten): drag up to four lines along edges that should be
  vertical or horizontal. One line straightens the photo; two vertical lines also set the
  vertical perspective (converging verticals), two horizontal ones the horizontal perspective.
  The lines stay on the photo while you adjust; right-click removes one.
- Edit metadata in the info panel: title, description, author, copyright, capture time (set or
  shift), camera, lens, focal length, aperture, exposure time and ISO, for one or many photos.
  Changes are stored in the catalog and in an XMP sidecar next to the photo; existing sidecars
  from Lightroom or darktable are updated, not replaced. The photo file itself is not changed.
  Each field can be reset to the value from the file. Title, description and author are
  searchable.
- Exported files (JPEG, TIFF, PNG and DNG) carry the photo's metadata: EXIF (camera, lens, exposure, aperture,
  ISO, focal length, capture time, author, copyright, description) and XMP with title, your own
  keywords and the rating. Edited values win over those from the file. AI keywords and the
  location are not written.
- The export subfolder next to the original can be set in Settings → Folders, for example
  `Export/JPEG` or `../Exports` (default `Export`), or exports can go into the original's own
  folder. It also applies to exports by AI agents.
- Batch rename (`F2` or right-click → "Umbenennen …"): a name pattern with date, time, number,
  camera, lens, folder and the old name, with a preview of every new name. Conflicts are shown
  before anything happens, existing files are never overwritten, XMP sidecars move along, and
  RAW+JPEG pairs keep a shared name.

### Fixed
- GPU editing works on systems that run DirectX 12 instead of Vulkan: the RAW tone mapping
  shader no longer fails to compile there. If a driver cannot compile the shaders, Lumenkorn now
  notices at startup and uses the CPU right away.
- CI runs again: a mask limit test no longer allocates about 12 GB.
- Lens correction for cameras with a built-in lens (bridge and compact cameras such as the
  Panasonic FZ1000, FZ2000/2500, FZ200/300/330, TZ/ZS and LX series): Lensfun lists their lens
  under the camera's own mount, a name that never appears in the photo's metadata, so no profile
  was found. Lumenkorn now uses the single lens of that camera.
- Distortion correction for all Panasonic cameras from the data the camera writes into every
  RW2 file, including models Lensfun does not know (FZ80/FZ82, TZ95 and newer). It also replaces
  Lensfun's distortion profile on Lumix system cameras: checked against the camera's own JPEGs it
  is clearly closer (on a strongly distorted G9 photo 0.4 px instead of 2 px off).
- The clipping percentages under the histogram count the whole preview. A reduced copy averaged
  small blown highlights away and showed 0 % where 0.2 % of the photo was clipped.

## [1.0.23] – 2026-10-27

### Changed
- Smoother work with large catalogs and masks:
  - Thumbnail generation no longer holds the catalog lock while writing files, so the library
    stays responsive during imports.
  - Develop serializes the settings once per change instead of about eight times, and the undo
    history is stored compactly. Brush painting no longer gets slower as strokes pile up.
  - Saving in Develop renders its thumbnails on one background thread, newest state wins,
    instead of a new thread per save competing with the live preview.
  - On network drives, Develop checks the original file at most every 1.5 s instead of on every
    slider move.
- AI:
  - Person and animal masks reuse the detection for the same photo, so every part after the
    first appears almost at once.
  - Tagging prepares images in parallel.
  - Repair handles nearby dust spots in one pass instead of one model run per spot.
- Panorama, HDR and focus stacking decode the next photo while the current one is processed.

### Fixed
- After a crash inside the AI index, semantic search and tagging stayed broken until restart,
  and the background chain thumbnails → AI → faces stopped. Both now recover.
- The edited badge and the new tile shape could be undone by a library reload that ran at the
  same moment.

## [1.0.22] – 2026-10-27

### Added
- While straightening, the crop shows a fine grid (about 30 px squares) for lining up edges and
  the horizon. It fades back to the thirds shortly after the last change.

### Changed
- White balance for RAW files is set in **Kelvin** (2000–25000 K), starting from the camera's
  white balance, instead of a relative −100…100 that often ran out of range. The slider moves
  evenly in mired. **Automatic** suggests a Kelvin value too. Older edits are shown in Kelvin
  and look the same. JPEGs and other finished images keep the relative temperature.
- When an exported file already exists, Lumenkorn asks once for the whole export: overwrite,
  export as well (`name-2`, as before) or skip. Originals in the library are never overwritten,
  and photos of the same export never overwrite each other.

### Fixed
- Exported DNGs now carry a large JPEG preview (2560 px) like Adobe's DNGs. Windows and image
  viewers that only show the embedded preview showed a tiny 256-px picture before.

### Dependencies
- Patch updates for Tauri (api, cli, build, dialog and single-instance plugins), vite,
  svelte-check, serde_json and sha2; base64 0.23.

## [1.0.21] – 2026-10-27

### Added
- Export to **DNG**, slightly lossy like Lightroom's lossy compression (linear data in JPEG tiles,
  a quarter to a third of the RAW's size). Either the finished photo with all edits, or the
  original image data without edits for developing in other programs.
- Export several formats at once, for example DNG to archive and JPEG to share.
- AI downloads queue up: clicking a second download while one is running starts it afterwards
  instead of doing nothing. **Download all AI components** gets everything in one go.

### Fixed
- Panasonic RW2 and Olympus ORF files lost their orientation, capture date and camera, because
  their EXIF data was not read. Portrait photos now stand upright. Photos already in the catalog
  are read again on the next start.
- After rotating a photo between landscape and portrait (or cropping it), the library grid and the
  filmstrip kept the old shape and cut the thumbnail off. They now follow the new shape.
- White balance **Automatic** stayed disabled after opening a photo, so it did nothing. Buttons that
  wait for the photo's settings to load now become active as soon as they are loaded.

## [1.0.20] – 2026-10-27

### Added
- White balance: **Automatic** estimates the color of the light and makes it neutral.
- The **Filter** button (formerly File type) can also show only edited or only unedited photos.

### Fixed
- In Develop, `Enter` takes the focus away from a slider, so the arrow keys move through the
  filmstrip again instead of changing the slider.
- `Enter` applies the crop, also right after typing a straighten angle or picking an aspect ratio.
- The Add/Subtract menus of a mask no longer get cut off at the left edge of the panel.

## [1.0.19] – 2026-10-27

### Fixed
- Panorama: objects close to the camera, such as a tree in the foreground, no longer appear as
  see-through double images. Each part of the panorama now comes from one shot, with the seams
  placed where neighbouring shots differ least, and only a narrow strip along the seams is blended.
- HDR, panorama and focus stacking apply the lens correction (distortion, color fringes,
  vignetting) before aligning the photos. Shots now line up at their edges, where they overlap.

## [1.0.18] – 2026-10-26

### Fixed
- The folder menu (right-click in the folder list) no longer runs off the bottom of the window for
  folders near the end of the list; it moves up, and scrolls if there are very many projects.

## [1.0.17] – 2026-10-26

### Added
- File type filter: **File type** in the toolbar lists the types in the current view (ARW, CR3,
  JPEG, PNG …) with their number, grouped into RAW and other formats; JPG and JPEG count as one.
  The filter works in the library and in Develop (filmstrip), together with search and stars,
  and also for the content search and the AI agent tool `search_photos` (`file_types`).
- Statistics: **Statistics** above the grid shows the photos of the current view (folder,
  project, person, with all filters): cameras, lenses, focal length, aperture, shutter speed,
  ISO, photos per month or year, time of day, keywords, people, countries, file types and
  ratings, plus the share of RAW, edited and located photos. Clicking a camera, lens,
  keyword, person, country or file type filters by it, and the statistics follow.

## [1.0.16] – 2026-10-21

### Added
- Settings → General: a switch turns off the map and place names. Then nothing is sent to
  OpenStreetMap: the Map tab is hidden, no map tiles are loaded, place search and the background
  look-up of place names stop. GPS data from the photos, place names already known and the map in
  the photo album (built in) keep working.
- Settings: the button at the bottom left is now **Settings** and opens a menu with sections for
  General (language, check for updates, data folder), Folders (default destinations for import,
  export and photo albums), Develop (Auto in your style), AI, Graphics card, Keyboard shortcuts and
  AI agents (MCP). The AI progress is still shown next to the button while it runs.
- Keyboard shortcuts can be changed: every command (rating, flags, views, develop tools, zoom,
  import/export, merging) can get other or additional keys; a key already in use is reported, and
  each command or all of them can be reset. Tooltips show the current key. Arrow keys, Enter,
  Space and Escape stay fixed.
- Auto in your style: Auto learns from your edits how you differ from its suggestions and adapts
  step by step, separately for each camera and for RAW/JPEG – first a fixed adjustment per camera,
  then depending on the brightness of the photo (from about 50 edits), later from similar subjects
  (from about 300). A slider is only changed once that demonstrably gets closer to your own results
  on your photos (each photo is predicted without itself). Everything stays local in `stil.json`;
  switch it off or reset it under Settings → Develop.

## [1.0.15] – 2026-10-21

### Added
- Photo album map: larger cities, major mountains with their height, rivers and lakes (Natural Earth,
  built in, works offline). How many appear depends on the area shown; your own places come first.
  Each layer can be switched off on the map page.

### Fixed
- Photo album: the map page now counts towards the chosen number of pages instead of being added on
  top, so the album keeps an even number of pages.

## [1.0.14] – 2026-10-20

### Added
- Photo album: alignment, font size, colour and bold for the date and place captions can be set when
  creating the album (and changed later for all captions at once); they are also the default for
  new texts.

### Fixed
- Photo album: typing in a text (for example the date and place caption) froze the window for a long
  time in larger albums, because every key press laid out and redrew all pages. Now only the page
  that changed is updated (about 250 times faster).

## [1.0.13] – 2026-10-20

### Added
- Photo album: the places on the map can be renamed or their names hidden.

### Fixed
- Place names are always written in Latin script. For places without a German name OpenStreetMap
  returned the local script (Japan: kanji); now the English or romanised name is used, or the
  part is left out. Names already in the catalog are looked up again once, and a saved album takes
  them over when opened. Japanese prefectures now appear in place names.

## [1.0.12] – 2026-10-20

### Added
- Photo album: date and place are written onto the page where a new day or place begins (date and
  place, date only, place only, or none). Your own texts can go above or below the photos (the
  photos move together) or anywhere on the page, with size, alignment, colour and bold; two fonts
  (Instrument Sans, Lora).
- Photo album: a map page (first or last page) with country outlines, the visited countries
  highlighted and a pin for every place, nearby places sharing one pin. It works offline.

## [1.0.11] – 2026-10-20

### Fixed
- Photo album: replacing a photo put the new one into a different spot on the page (often the
  first), so it looked as if the wrong photo had been replaced. The page now keeps its layout.

## [1.0.10] – 2026-10-20

### Added
- Photo album: the **Fotoalbum** button above a project or folder picks the best photos for a
  theme (vacation, travel, wedding, birthday, family and more, or your own description) and lays
  them out on pages in the chosen size (30×30, 20×20, A4, A3 or your own). Photos are rated by
  sharpness, exposure, stars and, with the AI set up, by how well they fit the theme; bursts and
  near-identical shots count once unless other people are in them, photos with 4 or 5 stars are
  always included, and the photos are spread over all days. The pages can then be edited:
  swap, remove or move photos, change a page's layout, drag a photo to change its crop, add or
  delete pages. The album is saved as a print-ready PDF (300 dpi, 3 mm bleed) plus one JPG per
  page. By default only edited photos and JPEGs are used, no unedited RAW files.

### Security
- Crafted image files (PNG, TIFF, EXR) whose header claims a huge size no longer make Lumenkorn
  run out of memory and close; the limit now depends on the free memory. Originals over 1 GB are
  no longer read into memory as a whole.
- AI agents (MCP): exports only go to folders inside the library or the Pictures folder, at most
  500 photos per call; requests with `Origin: null` or a foreign `Host` header are refused.
- Place names: coordinates sent to OpenStreetMap are rounded to about 100 m.
- Import never replaces a file that appeared in the target folder while copying.
- Stricter content security policy; a damaged saved album is ignored instead of loaded.
- Dependencies: rustls 0.23.46 (TLS fixes), zip 9, updater plugin 2.14; GitHub Actions are
  pinned to commit hashes.

## [1.0.9] – 2026-10-20

### Fixed
- Develop: closing the window right after a change (within half a second) lost that change, and
  an open crop was not applied. Pending edits are now saved before the window closes.
- Develop: "Straighten" and restoring a snapshot could land on the next photo when you switched
  photos while they were still running.
- Repair: patches computed with lens correction were placed off by the lens distortion once the
  correction was turned off. They are now left out and shown as needing a recompute.
- Develop: a rare crash when a photo changed on disk while it was being loaded.
- Import: checking whether photos are already in the library was slow in large catalogs; a
  missing index is back (catalog migration 22).
- People: when a photo file changed on disk (another editor, a sync tool), face detection ran
  again and dropped confirmed people, hidden faces and "not this person" decisions. These now
  carry over to the newly detected faces, and a file whose content is unchanged (only its date)
  is not analyzed again.
- A crash while loading an AI model, in the GPU pipeline or while exporting one photo no longer
  disables that part until the app restarts; an export carries on with the next photo.
- Masks: undoing a refinement of an object mask could show the refined mask or the earlier one,
  depending on what was still cached. Every refinement is now stored as a new mask.
- Merge: HDR, panorama and focus stacking now say which photos could not be aligned instead of
  silently stacking them unaligned.
- RAW: files with unusable color matrix or crop data in their metadata no longer crash the
  decoder; they fall back to the generic path.
- AI models are downloaded from fixed versions and checked against SHA-256; cancelling a
  download keeps the part already loaded and reacts within seconds. Searching in English no
  longer has words like "an" or "die" translated as German.
- Robustness: corrupt repair or noise-reduction files, oversized brush data, a source folder
  that suddenly appears empty (sleeping network drive), impossible dates and huge clock shifts
  on import are handled instead of crashing or marking all photos missing.

### Changed
- Library: the loupe now shows photos at full resolution right away when the screen has more
  pixels than the 2048 px preview, not only after zooming in. While you flip through photos it
  prepares the next one in the direction you are going, so it is sharp as soon as it appears.
- Performance: removing a large source folder, the daily clean-up and AI search no longer hold
  the catalog for seconds; scrolling quickly through many photos no longer queues thousands of
  thumbnail jobs; a photo is decoded once when several views ask for it at the same time; the
  histogram is computed once per preview; the GPU pipeline reuses buffers better and falls back
  to the CPU straight away for sizes it could not handle; RAW files are opened once instead of
  three times.
- Map: tiles are written atomically, and offline the map and place names back off instead of
  retrying constantly.
- AI agents (MCP): the access token comes from the system's random source, and long tool calls
  are no longer sent twice after a timeout.

## [1.0.8] – 2026-10-19

### Added
- Map: "Suggest locations…" gives photos without a location the location of a photo with GPS
  (e.g. from a phone) taken within a few minutes. It runs only when asked, on the photos of the
  view or the selection, and saves only the suggestions you confirm. A camera clock that is off
  is estimated per camera from the matching times, or entered by hand.
- Import: the capture time can be corrected per camera before copying, for cameras that still
  ran on home time or were simply off. Folders, file names and the EXIF and XMP time stamps of
  the copies get the corrected time; the files on the card stay unchanged, and each copy is
  still verified byte for byte (against the shifted original). "Estimate" derives the
  difference from photos with a location already in the library, e.g. from a phone.
- Develop: tone curve below color grading, modeled on darktable's RGB curve. One curve for RGB
  and one each for red, green and blue, drawn over the channel's histogram; up to 16 points
  joined by a monotone spline (no overshoot). "Preserve colors" (default on) applies the RGB
  curve to brightness and keeps hue and saturation; off, it works per channel as in Lightroom.
  CPU and GPU evaluate the same lookup table. Copying the "Light" settings includes the curve.

### Fixed
- Develop: on large or high-DPI screens the fitted view showed a 2048 px preview scaled up, so
  it only looked sharp after zooming in. When the screen needs more pixels than the preview
  has, the fitted view now loads the whole image at screen resolution from the full file, as
  zooming already did; the before view as well. While a slider moves, the preview stands in.
- Map: right-click → "Move N selected photos here" did nothing. The menu sat inside the map,
  where Leaflet stops clicks before they reach the interface; it now sits next to it.

## [1.0.7] – 2026-10-18

### Added
- Map view (third tab next to Library and Develop, shortcut `M`): the photos of the current view
  appear as clustered markers on an OpenStreetMap world map. Clicking a marker or cluster
  selects those photos in the filmstrip. A location can be set by searching for a place, by
  dragging photos from the filmstrip onto the map, or from the map's context menu, and removed
  again. The filmstrip marks photos that have a location.
- GPS data from EXIF is read when scanning; photos already in the catalog are filled in once in
  the background. Locations set by hand are stored only in the catalog, the files are not changed,
  and a rescan does not overwrite them (catalog migration 21).
- Every location gets a place name (place, region, country), looked up in the background
  through OpenStreetMap's Nominatim service (at most one request per second). Requests are
  bundled: one answer covers every waiting photo inside the outline of the place it names, so 50
  photos from the same town cost one request, and photos across a town border still get their
  own name. Names are remembered per area of about 1 km. The info panel shows the location with a
  link to the map.
- Map tiles are fetched from OpenStreetMap and cached on disk for 7 days. Leaflet and
  Leaflet.markercluster are used for the map and listed in the credits.

### Changed
- The library search also covers place names, so “Ubud” finds the photos taken there.
- The map and place names need an internet connection and contact OpenStreetMap; coordinates
  are sent to Nominatim to look up names. Everything else stays local.

## [1.0.6] – 2026-10-13

### Changed
- If the catalog was created by a newer Lumenkorn version, the app no longer quits with an
  error. It opens a screen that checks for the update right away and installs it; without a
  connection it links to the releases page. The catalog is not touched.

### Added
- `LUMENKORN_DATA_DIR` lets the app use its own catalog and cache, for trying out development
  builds without upgrading the real catalog.

## [1.0.5] – 2026-10-13

### Changed
- RAW development now follows darktable 5.0's default scene-referred workflow with the sigmoid
  tone mapper, translated from darktable's C code to Rust (`crates/lumenkorn-develop/src/dt/`):
  sensor white and black levels from rawspeed's camera database, white balance as shot by the
  camera, highlight reconstruction “inpaint opposed”, RCD demosaicing (X-Trans: Markesteijn,
  1 pass), exposure +0.7 EV minus the camera's exposure compensation, camera matrix to linear
  Rec.2020, color calibration with CAT16 from the camera's illuminant, and sigmoid tone mapping
  (contrast 1.5, per channel, 100 % hue preservation) on CPU and GPU. Lumenkorn's own default
  contrast, saturation and vibrance for RAWs stay on top. Lumenkorn's own base curve and
  highlight reconstruction for RAWs are removed.
- License: from this version on Lumenkorn is licensed under GPL-3.0-or-later (`LICENSE`),
  because it contains code translated from darktable. Releases up to and including 1.0.4 remain
  available under MIT OR Apache-2.0. `LICENSE-MIT` and `LICENSE-APACHE` are removed.

### Added
- "About Lumenkorn" (ⓘ at the bottom left of the sidebar): version, license, a note that the code
  is largely written with an AI assistant, links to the source code and license, and all
  open-source projects and AI models Lumenkorn uses.
- A compact table of sensor white and black levels from rawspeed's `cameras.xml`
  (LGPL-2.1-or-later), generated by `tools/rawspeed_white.py`.

### Fixed
- RAW: color casts in clipped highlights are gone: orange patches with hard edges on sunlit
  skin, pink and green streaks in clouds, pink cores of blown clouds. Causes were a too low
  sensor white level (rawler uses 15360 for the Sony A7 IV, the data reach 16383, so real values
  counted as clipped), rawler's clipping step that mixed every pixel above 1.0 halfway with
  grey, and Lumenkorn's own heuristics. With Highlights −100, detail above the old curve's white
  point can now be recovered, because the sigmoid never clips hard.
- Vibrance protected skin tones with a hard switch (R > G > B), which could create edges where
  two channels are equal; the transition is now smooth.
- Thumbnails of edited RAW photos are created again once (catalog migration v20).
- Masks and repairs: brush, object click, gradients and the HSL picker now also work in the
  zoomed view. Until now the tools were only shown in the fitted view; when zoomed in, clicks
  and strokes moved the image instead.
- RAW files without an embedded preview get a thumbnail developed with default settings instead
  of failing at every start.
- Log: no more Vulkan loader messages and rawler TIFF warnings with backtraces at every start.

## [1.0.4] – 2026-10-12

### Fixed
- RAW: sunlit skin no longer shows flat yellow-green patches when highlights or exposure are
  pulled down. Partly clipped areas now estimate the clipped channel from the measured ones and
  the colour of the nearly clipped surroundings, so skin stays skin-coloured; areas where all
  three channels are clipped become neutral white without brightness steps. Thumbnails of
  edited RAW photos are created again once.

## [1.0.3] – 2026-10-12

### Added
- Import from a memory card (`Ctrl+Shift+I`): choose photos by day or one by one with previews,
  copy them to `Target\YYYY\YYYY.MM.DD[_Occasion]` and rename them to
  `YYYYMMDD_HHMMSS_Number` (capture time, camera image number). RAW/JPEG pairs and `.xmp`
  files stay together; photos already in the library are recognized. Copies are verified
  byte for byte, and the originals can be deleted from the card afterwards.

### Fixed
- RAW: blown-out highlights (a white wall in the sun) no longer turn pink or magenta. Channels
  that hit the sensor's maximum are reconstructed instead of being lifted by the white balance
  on their own; areas where several channels are clipped become neutral white. Thumbnails of
  edited RAW photos are created again once.

### Changed
- RAW photos look like the camera's own JPEGs by default instead of washed out: a new base tone
  curve (brighter midtones, deeper shadows, white at the sensor's clipping point with a little
  room left for highlight recovery) plus a stronger base contrast, saturation and vibrance, all
  matched against the embedded JPEGs of 14 Sony ARW files (midtone contrast about 99 % and
  colourfulness about 98 % of the camera, before 71 % and 75 %). The sliders still start at 0;
  −100 and +100 keep their full effect (before, contrast above about +80 did nothing for RAWs).
  Black-and-white edits keep their grey tones. Edited RAW photos look brighter than before.

## [1.0.2] – 2026-10-12

### Fixed
- Masks: “Person”, “Animal”, “Object” (click) and the sky refinement no
  longer come out squeezed and shifted towards the bottom left in portrait
  photos and any aspect ratio other than 3:2 landscape. The Segment Anything
  export had the crop for 3:2 baked in; Lumenkorn now crops the mask itself.
- Masks: “Person” and “Animal” leave a small margin around the detected box,
  so feet and tails are no longer cut off at the box edge.
- Masks: the cached Segment Anything analysis is redone after switching lens
  correction on or off, so clicks match the shown geometry.
- Library: a subfolder that cannot be read for a moment (e.g. on a NAS) no
  longer marks all photos in it as missing.
- People: rejecting a face twice no longer forgets the first “not this
  person”.
- Develop: switching photos back and forth quickly could open the wrong
  photo; AI mask results arriving after a photo switch went to the wrong
  layer.
- Updates: a failed download can be retried without restarting the app.
- AI agents (MCP): the HTTP server accepts only exact local origins.
- Deleting rejected photos: a file on a disconnected drive or network share
  no longer counts as “already deleted”, so the photo and its edits stay.
- Thumbnails: a file that crashes the decoder is marked as failed instead
  of stopping thumbnails for every photo after it.
- A crash inside one task no longer leaves the catalog locked until the
  app is restarted.
- Library: two scans adding the same new file at once (e.g. after an HDR
  merge while the folder is watched) no longer drop the whole batch.
- AI downloads: truncated model files are rejected instead of being kept as
  broken models; the ONNX Runtime archive is checked against its SHA-256.
- Starting Lumenkorn a second time brings the open window to the front
  instead of opening the same catalog twice.
- A catalog from a newer Lumenkorn version is not opened (and not changed);
  errors opening the catalog are shown instead of quitting silently.
- Develop: a photo changed in another program is reloaded instead of
  showing the old content until it drops out of memory.
- Lens correction: when a Sony lens reports colour fringing but no
  distortion, the camera's fringe correction is kept together with the
  Lensfun distortion profile instead of being replaced.
- Folder watching: constant writing in a source folder (tethering, cloud
  sync) no longer delays new photos forever; changes are picked up at least
  every 15 seconds.
- Develop: switching photos could briefly show the preview of the previous
  photo's settings.

### Changed
- Portrait RAWs open faster and need less memory: they are scaled down
  before being turned upright, and lens data is read from the file header
  instead of the whole file.
- Zooming in Develop no longer blocks other requests while the full
  resolution is loading.
- Folder watching only looks up the photos in the reported folders instead
  of the whole source folder on every change.
- Export needs less memory: no extra full-size copy before lens correction
  or of the prepared image; lens profiles with only vignetting are applied
  without resampling. Only one export runs at a time.
- HDR and panorama keep at most half of the free memory for cached frames on
  Windows too (before: a fixed 3 GB); focus stacking keeps its reference in
  half precision.
- Person and animal masks, face parts and hair edges use all CPU cores;
  Segment Anything no longer copies the photo analysis on every click.
- Large libraries: rating or flagging no longer recalculates the layout of
  every photo in the grid and filmstrip; reloads triggered in the background
  are bundled, and a reload can no longer undo a rating made a moment ago.

## [1.0.1] – 2026-10-11

### Added
- AI agents (MCP): a built-in Model Context Protocol server lets Claude,
  ChatGPT/Codex and other agents search, view, rate, tag, develop, mask and
  export photos. Off by default (AI → AI agents); stdio via `lumenkorn --mcp`
  (starts the app if needed) and local HTTP with an access key. No tool
  deletes anything; changes show up live and can be undone in Develop.
- Updates: shortly after starting, Lumenkorn checks once for a newer release
  on GitHub, shows what changed and asks. “Install now” downloads it, checks
  its signature, installs and restarts; “Later” asks again at the next start.
- Masks: “Person” selects the whole person or one part (facial skin, hair,
  eyes, iris, eyebrows, lips, body skin, clothes) of everyone in the photo;
  “Animal” selects all animals, birds, mammals or reptiles. Uses OWLv2 to
  find them, MediaPipe Selfie Multiclass and Face Mesh for the parts and
  Segment Anything for outlines (all Apache 2.0, downloaded with the AI
  masks; about 177 MB more).

### Changed
- Develop: the tone sliders now split the range like in Lightroom.
  Highlights and Shadows work on the bright and dark half of the image,
  reaching into the midtones; Whites and Blacks only move the ends of the
  scale (white and black point) and leave the midtones nearly untouched.
  Before, Highlights reached only the brightest areas while Whites lifted
  almost the whole image. Existing edits that use these sliders look
  different; their thumbnails are rebuilt once.
- Auto: sets Whites and Blacks before Contrast and goes only part of the way
  to the targets, so the values depend on the photo instead of sticking to
  the limits (Whites +70, Blacks −50, Contrast +25).

### Fixed
- After a restart the large view could show an older, unedited preview
  from the WebView cache while the filmstrip showed the edit.

## [1.0.0] – 2026-10-11

### Added
- Develop: “Schwarzweiß” next to Auto (`V`) turns the photo black and white.
  The conversion runs after HSL and the local adjustments, so the HSL
  luminance sliders work as the gray mix (darker blue sky, brighter skin)
  and masks can't tint it again. Color grading applies afterwards and tones
  the result (split toning, sepia). Presets and copied settings carry it in
  the color group.
- Develop: “Auto” at the top of the Basis tab (`Ctrl+U`) sets exposure,
  contrast, highlights, shadows, whites, blacks and vibrance so the photo
  looks balanced. It develops a small copy with the real pipeline and brings
  each slider in turn to a target (median brightness, no new clipping,
  visible shadows, full tonal range), so it fits the base curve, lens
  correction and crop. Night shots and scenes with large bright areas (snow,
  sky) are brightened only a little. `Ctrl+Z` undoes it.
- People: groups such as “Familie” or “Freunde”. “+ Gruppe” in the people
  overview creates one; each group is a collapsible section like “Unbenannt”
  (remembered across restarts), with its people inside. Drag a person's card
  onto a group, or use the folder icon on the card, to assign it; named
  people without a group are collected under the collapsible “Sonstige”, all
  unnamed groups under “Unbenannt”. Groups can be renamed (double-click) and
  deleted without losing the people. The sidebar lists people by group too,
  each group collapsible on its own; drag a person onto a group there, or
  onto “Sonstige” to take it out. Catalog update to version 14.
- Develop: lens correction for RAW files, on by default (“Objektiv” in the
  Basis tab, below Color Grading). It removes distortion, color fringes and
  vignetting using the correction data the camera writes into the RAW (Sony
  ARW, DNG opcodes) or a profile from the bundled Lensfun database (about
  1,500 lenses, CC BY-SA 3.0). Distortion and color fringes come preferably
  from the camera, vignetting preferably from Lensfun (Sony's own data only
  compensates part of it). The panel shows where the data comes from; the
  image is enlarged just enough to avoid empty borders. Masks, repairs and
  the horizon detection work on the corrected image. Older edits with brush
  or AI masks keep the correction off so the masks do not shift. Thumbnails of
  edited RAWs are regenerated once (catalog version 13).
- Presets: save settings under a name and apply them to photos, from the
  right-click menu (grid, filmstrip, single view, Develop) → “Preset
  anwenden”. In Develop, hovering a preset in the menu shows its effect on
  the open photo; a click applies it (`Ctrl+Z` undoes it), also to all
  selected photos at once. “Neues Preset aus diesem Foto …” saves the edit of
  the clicked photo and lets you choose what belongs to it: white balance,
  light, color, HSL, color grading, details, masks (without AI masks) and
  crop/rotate. “Presets verwalten …” renames and deletes them. Catalog update
  to version 12.
- AI sky detection: “Himmel” uses the open-source sky model skyseg (U²-Net,
  MIT license), downloaded with the AI masks (about 176 MB more). It also
  finds dark cloud banks, haze and dusk skies and does not take walls or
  foliage for sky; uncertain edges (tree tops, branches) follow the colors of
  the photo. Without the model the previous detection is used. After the
  update, “KI-Masken herunterladen” in the AI dialog loads only the missing
  sky model.
- Develop: Color Grading below HSL, as in Lightroom – color wheels for
  shadows, midtones, highlights and global (drag for hue and saturation,
  double-click resets), luminance per range, blending and balance. Tints
  never brighten or darken; black and white stay neutral.
- Develop: “Dunst entfernen” (Dehaze) in Details, below Sharpening.
  Removes haze with a dark-channel estimate but a neutral haze color, so
  colors keep their hue instead of drifting blue or yellow; the lost
  brightness is given back in the midtones. Negative values add haze.
- English user interface. Lumenkorn follows the system language; **DE / EN** at
  the bottom left of the sidebar switches it. Backend messages, AI keywords
  for newly analyzed photos and the Windows installers (German and English
  MSI) follow too. `npm run i18n` checks that every text is translated.
- People: reassign or remove a person for all selected photos at once
  (info panel → “Personen in der Auswahl”).
- Confirm several suggested faces at once: select faces in the review
  (click, `Shift`-click, `Ctrl+A`) or photos in a person's grid (info panel).
- “‹ Personen” in a person's photo view returns to the people overview, or
  to the face review it was opened from.
- Rename people who already have a name, e.g. “Max” → “Max Mustermann”:
  double-click or right-click the name in the sidebar, or click it under
  “Personen verwalten”. Open suggestions stay open, and an existing name
  merges both people after confirmation.
- Collapsible sidebar sections (Projects, People, Folders), remembered
  across restarts.
- Compare is reachable from everywhere: `C` also in Develop, `Enter`/`E` with
  several photos selected, and the context menu.
- Develop: “Original zeigen” button in the toolbar shows the photo without
  edits (click toggles, press and hold for a quick look; `\` still works).
- Develop: `Tab` moves through the sliders with the value selected, ready to
  type; `Enter` applies, `Esc` reverts, arrow keys nudge (`Shift` ×10).
- Select several folders in the sidebar with `Ctrl`-click (or a range with
  `Shift`-click) and add them to a project at once, or create a new project
  from them, via right-click. `Esc` clears the selection.
- Automatic dependency updates: Dependabot checks weekly; small updates are
  merged after green CI and produce a new nightly MSI, breaking ones stay open
  for review. CI tests rawler against real RAWs from seven cameras.
- Release workflow started by hand builds the installers as a test without
  creating a release; tauri-action updated to v1.
- CI builds a Windows MSI after every green push to `main` and publishes it
  as the rolling “nightly” pre-release.

### Changed
- Develop: “Auf Original zurücksetzen …” at the bottom of the Basis tab
  removes all edits of the photo (sliders, masks, repairs, noise reduction,
  crop) after a warning; snapshots stay, `Ctrl+Z` undoes it. It replaces the
  “Zurücksetzen” button above Export, which did the same without asking.
- Compare shows the filmstrip too. Clicking a photo there replaces the
  highlighted one; `Ctrl`/`Shift`-click adds or removes a photo.
- The filmstrip (single view, Compare, Develop) scrolls through all photos,
  not just the 30 before and after the current one; the mouse wheel scrolls
  it sideways.
- Develop: HSL moved below Details and noise reduction.
- People: all unnamed groups are collected under a collapsed “Unbenannt”
  (Unnamed) section, largest first, so the overview stays short; single faces
  are shown from there on request.
- People: the name of an opened person or group (face review and photo view)
  can be changed by clicking it; entering an existing name assigns the group
  to that person.
- The window starts maximized; `F11` toggles fullscreen.
- RAW detail: Bayer sensors are demosaiced with RCD instead of PPG (sharper
  fine detail, far fewer maze and false-color artifacts), Fujifilm X-Trans with
  Markesteijn instead of bilinear. RAWs also get capture sharpening at sensor
  resolution (luminance only, halo-limited, threshold adapts to the measured
  noise), as Lightroom applies by default. Thumbnails of already edited RAWs
  are regenerated once after the update.
- Export defaults to an `Export` subfolder next to each original. Folders
  Lumenkorn creates for this are marked (`.lumenkorn-export`) and not added to
  the library.
- Crop opens with the aspect ratio “Original” (or the ratio of an existing crop).
- AI noise reduction is much stronger. The noise estimate now also looks at
  half resolution (camera noise is spatially correlated and was underestimated
  about 2×), color noise gets an extra half-resolution pass, and the strength
  slider maps 0 / 50 / 100 to 0.75× / 1.5× / 3× the estimate (default 50).
  Already denoised photos keep their old result until recomputed.
- Performance, measured with 50 000 photos and 24 MP images:
  - **Library:** first face analysis ~9× faster per photo; saving AI results
    ~4× faster; project filters and the project list ~10× faster; naming or
    assigning people ~30× faster. Unedited JPEGs open at full size instantly
    (the original file is shown instead of being re-encoded).
  - **Develop:** brush masks up to ~40× faster; RAWs load ~30 % faster with
    ~40 % less memory; local adjustments about twice as fast.
  - **Merge:** focus stacking needs about half the memory, 10–25 % faster;
    HDR loads each photo at most twice.
  - **AI:** faster semantic search; noise reduction needs half the memory.
  - **Interface:** the info panel no longer reloads on every rating, and
    compare loads at most two full-size photos at a time.

  Catalog update to version 11 runs automatically on first start.
- Code cleanup: duplicated logic merged, unused code removed, comments brought
  up to date. No visible changes; leftovers of the withdrawn DirectML backend
  are gone.

### Fixed
- People: the face review of a person or group has “‹ Personen” at the top
  left, like a person's photos (it showed “‹ Raster” there plus a second back
  button). `Esc` also closes the review.
- Sky detection selected far too much (walls, grass, foliage, studio
  backdrops) – and after a first fix found hardly any sky. Each area must now
  look like sky as a whole: clearly blue (also with clouds, haze or at dusk),
  or bright grey with a level horizon below it. Clouds and strips of sky that
  do not reach the top edge join the sky they touch, unless they lie below
  it (rocks, snowfields, buildings). SAM only refines the edge. The log
  records why an area was or was not taken as sky. Muted dusk skies (grey-blue
  above, yellowish-grey below, with contrails) are found too.
  Existing sky masks keep their old result until created again.
- Choosing another folder, project or person in Develop no longer jumps back
  to the Library: the open photo stays if it is part of the new view,
  otherwise the first photo there opens.
- Very large photos got no thumbnail and could not be edited (“Memory limit
  exceeded”): panoramas, upscaled JPEGs, 16-bit TIFFs from about 30 MP and
  32-bit float TIFFs from astro stacking. Huge images are decoded one at a
  time, and the editing preview averages them down while converting instead
  of first building a full-size float copy (420 MP panorama: 1.3 GB instead
  of about 6 GB). Failed thumbnails are retried automatically on the next
  start.
- Crash during AI noise reduction (or other AI functions) on the GPU while
  face recognition ran in the background: the WebGPU runtime does not allow
  two models to compute at the same time, so GPU runs now take turns.
- A project containing a drive root (e.g. `D:\`) showed no photos.
- Panoramas with a tilted pan kept a wavy horizon: leveling was undone by the
  final centering step.
- AI model downloads failed on slow connections (total time limit); they now
  only stop when no data arrives for 60 s and resume interrupted downloads.
- The GPU preview could show a stale source (e.g. without the latest repair).
- The GPU mask cache discarded the most recently used masks first.
- HDR results took the capture info (exposure, ISO) from the first selected
  photo instead of the middle exposure.
- Semantic search in a folder, project or person found too little: ranking
  now happens within the current scope; deleted photos leave the index.
- Repair, denoise and downloads stayed blocked until restart after an internal
  error.
- Face thumbnails could show another face after faces were deleted.
- Keys pressed while the AI dialog was open changed the photos behind it.
- People view showed a success message after an error; several actions failed
  without any message.
- New folders always appear in the folder tree, also when they are empty or
  contain only unsupported files. Previously a folder only showed up once it
  held a supported photo.
- Scans report skipped files in unsupported formats (e.g. HEIC from phones)
  and unreadable entries; “Neu einlesen” always confirms that it ran.
- `.jfif` / `.jpe` files are recognized as JPEG.
- File-watcher updates also apply when a reported path is spelled differently
  from the source folder (Windows 8.3 short names, symlinks).
- Person view now refreshes after changing assignments, so wrongly assigned
  photos disappear immediately; if a person ends up without photos, the view
  switches to the new person (or to all photos).

## [0.1.0] – 2026-10-02

First public version. The project was developed under the working title
“Lichtwerk”; existing catalogs from that version are taken over automatically
on first start.

### Library
- Source folders with live file watching (only changed paths are re-scanned),
  folder tree, projects, star ratings and pick/reject flags.
- Full-text search (SQLite FTS5 with trigrams) across file names, folders,
  camera, lens, keywords and people.
- Fast thumbnails from embedded RAW previews; edited photos show their edit.
- Culling: `X` rejects, `Shift+X` rejects and advances, rejected photos can be
  moved to the trash or deleted permanently.
- Side-by-side compare and 1:1 zoom.

### Develop (non-destructive)
- Linear RAW pipeline (rawler) with white balance, exposure, tone, clarity,
  color, HSL with eyedropper, sharpening, crop and straighten with automatic
  horizon detection.
- Local adjustments: linear and radial gradients, brush, color range with
  eyedropper, and AI masks (subject, sky, object).
- GPU processing via wgpu (Vulkan, DirectX 12, Metal) with CPU fallback.
- Copy/paste of basic settings with `Ctrl+Shift+C` / `Ctrl+Shift+V` or the
  context menu.
- Export to JPEG, 16-bit TIFF and PNG.

### Local AI (optional download, runs offline)
- Automatic keywords and semantic search (CLIP).
- AI noise reduction (DRUNet), AI repair / object removal (LaMa).
- Face detection and grouping into people (YuNet, SFace).

### Merge
- HDR from exposure brackets (alignment, measured exposure ratios, de-ghosting,
  chained alignment for wide brackets up to ±6 EV).
- Panorama (any shot order, multi-row, cylindrical / spherical / perspective
  projection, exposure compensation, auto-crop).
- Focus stacking (alignment including focus breathing, Laplacian pyramid fusion).
- Results are stored as linear 16-bit OpenEXR next to the source photos and
  develop like RAW files.
