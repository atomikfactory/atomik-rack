# First steps

Welcome to Atomik Rack. This page gets you from an empty screen to a beat you can export. The rest of the manual (the table of contents on the left, the search field at the top) explains every part in detail.

## What the screen shows

- **The start screen** appears when the program opens. It offers a new song, the templates (a genre's first bars, ready to change), your recent songs and the example songs. The two buttons of the Guided tours card (Help > First Song Tour and Help > First Beat Tour) walk you through a song or a beat, one step at a time.
- **The song** is a list of tracks, each with clips on a time line. The ruler on top counts bars; the transport (play, stop, record, tempo) is in the bar at the top.
- **The rack** holds the instruments and effects of the song, with their knobs and cables. The **Mixer** (F5) shows a channel for every track, with its level, pan and effects.
- **The browser** lists sounds, patches, kits and samples. Double-click a row, or drag it into the song.

## Make a first beat

1. Choose Create > Create Instrument and pick an instrument (a synth for a bass or chords, the Drum machine for drums). It gets a track of its own.
2. Draw a clip on the track: with the pen tool, drag across the bars you want. Double-click the clip to open it.
3. Add notes with the pen tool (or click the steps of a drum pattern), then press Space to listen.
4. Turn on the loop, set the tempo by double-clicking the BPM number, and add more tracks the same way.

## Load sounds

Instruments come with presets. Right-click a device and choose Browse Patches to load another one, or open the browser to find kits, patches and samples. Drag an audio file from your computer onto the song to use it as a clip.

## Record

Connect a MIDI keyboard or an audio input (Options > Audio and MIDI Setup... picks them), arm the track with the record button of its header, then press the record button of the transport and play.

## Mix

Open the **Mixer** (F5). Drag a fader to set a channel's level, and use the pan, mute and solo buttons. To add an effect to a track, press Ctrl+E (Cmd+E on macOS), type a few letters of its name and press Enter.

## Save and export

Ctrl+S (Cmd+S) saves the song. File > Export > Export Song as Audio File writes an audio file of the song, from its start to where the last clip and the effects' tails end.

## Where to get help

- **Help Mode** (Shift+F1): point at any control to read what it does.
- **Command Palette** (Ctrl+Shift+K, Cmd+Shift+K on macOS): type a few letters of any command and press Enter.
- **Edit > Undo History** lists every edit; click a row to go back to the song as it was then.
- The [step-by-step tutorials](https://atomikcircus.com/atomik-rack/tutorials/) show the rest, with pictures.

## The main window

The main window has the transport bar, the arrangement, the rack, the mixer and the file browser. Each part explains its
controls in Help Mode, which links here.

- **The transport bar.** Play, Stop, Record, Loop and the metronome, the tempo and the time signature, the locators of
  the loop range, tap tempo and Q Rec (it snaps the notes you record to a grid). The bar holds what it has room for and
  the rest sits in the menu at its right end. The small lamp in the corner of the tempo readout lights while something
  runs in the background (a render, an analysis, a scan, indexing or a plugin calculation); point at it to see what.
- **The arrangement.** One row per track, with Mute, Solo and Arm buttons, the automation lanes under it and the clips
  in time. The tools in the corner (Select, Pencil, Eraser, Razor, Speaker, Mute, Magnifier and Hand) change what a
  click and a drag do, and the snap grid next to them sets where clips and points land. An audio track header also has
  a TUNE button, which shows the track's tuner as the TUNER button of its rack panel does. A double-click on a track
  header (away from its name and buttons) selects the track's device and scrolls the rack to it. Right-click a header
  and choose Record Stretch to give the new recordings of an audio track a stretch type (Beats, Tonal or Repitch): the
  clip then follows the song tempo from the tempo it was recorded at. Off, the default, leaves recordings as they are.
- **The piano roll.** Opens on a note clip. It has the select, pencil, eraser, razor and mute tools, a snap grid, quantize,
  a scale with a root and a kind that notes can snap to, chord stamps, and the controller lanes under the velocity lane.
- **The editor tabs.** While an editor fills the lower pane, a row of tabs at its top switches between them: Piano
  Roll, Steps, Tab, Chords, Trainer, Sampler, Slices and Audio. The open editor is lit; a click on another tab opens
  it on the current selection (the piano roll, the tab editor and the step editor keep the same note clip). A tab whose
  editor cannot open is greyed, and its tooltip says what to select or add (a drum machine, a sampler, a loop slicer,
  an audio clip, a note clip). **Esc** in any editor other than the piano roll goes back to the piano roll, once
  nothing of the editor's own uses it first: a text field, a drag, a selection or a fret being typed take the first Esc
  and the next one goes back. In the piano roll Esc closes the clip as before. View > Editors has **Back to Piano
  Roll**, **Next Editor** and **Previous Editor** (Ctrl+Tab and Ctrl+Shift+Tab; Ctrl+Tab on macOS too) to cycle through
  the tabs that can open. The windows (Fretboard, Piano Keys, Video) are not tabs.
- **Finding your way around a long song.** View > Song Overview shows the whole song in miniature under the
  arrangement's ruler: a block for each clip, the loop and its locators, the song end, the markers and the playhead,
  with a frame around what the timeline shows. Drag the frame to scroll, drag one of its edges to zoom (the opposite
  edge stays where it is), or click anywhere on the strip to bring that part of the song to the middle of the view
  (keep the button down to go on scrolling). A thin scrollbar runs down the right edge of the tracks, and the minus
  and plus buttons under it make every track shorter or taller; the piano roll has the same bar and buttons for its
  keys. On a touchpad that sends pinch gestures (a Mac's), pinching zooms the time axis around the pointer, as Ctrl and
  the mouse wheel do. In the piano roll the notes of the other clips of the same track show faint behind the open
  clip, to line a part up with what comes before and after: the NEIGHBOURS button in the scale bar (or Neighbouring
  Clips in the notes menu) turns them off. Next Clip (Page Down) and Previous Clip (Page Up) open the next or the
  previous note clip of the same lane in the piano roll. The overview is shown or hidden for all songs, like the
  marker strip. The piano roll and the audio clip editor show the same strip under their toolbar, with the open clip
  in miniature (the notes of the clip, or its waveform and warp markers): the frame marks what the editor shows, and
  dragging it, dragging its edges or clicking outside it works as in the arrangement.
- **Two views of the song.** View > Split Arrangement divides the arrangement into two views, one above the other,
  with a divider between them that you drag to give one more room. Each view has its own horizontal scroll and zoom and
  its own vertical scroll, so one can show the whole song while the other works close up on a bar. The two share the
  song: a clip selected in one is selected in the other, the playhead is the same, and an edit made in either is one
  step of the same undo history. The view under the pointer is the one that takes the keys and the tools; a drag or an
  open menu keeps its view until it ends. The marker list and the inspector stay with the upper view. The split and
  the divider are remembered between runs.
- **Several lanes in one piano roll.** When a track has two or more note lanes that hold clips, a numbered, coloured
  chip for each lane appears after the NEIGHBOURS button. The open clip's notes are on top; the notes of the other
  lanes' clips are layered behind it in their lane's colour (the colour set on the lane, else one chosen from its
  number). Click a chip to hide or show that lane's notes (the open clip's lane, outlined, always shows). With the
  Select tool, click a note of another lane to make its clip the open one and edit it; the other tools draw over it as
  they do on the empty grid.
- **Muting notes and drawing runs of notes.** The piano roll has the Mute tool (MUT in the toolbar, key Y): click a
  note to mute or unmute it, or a note of a selection to flip the whole selection. A muted note stays in the clip, is
  drawn hollow and is not played. With the pencil, hold Shift and drag across the grid to paint a run of notes on the
  row you pressed on, one for each grid step the pointer crosses (the pointer going back keeps what was painted);
  dragging up or down from the press changes the velocity of the notes painted from there on. A plain pencil drag
  still draws one longer note.
- **Note tools on whole tracks.** The track header menu has Note Tools on Track: quantize (with the quantize panel's
  last settings), transpose by a semitone or an octave, make legato (with an overlap or a gap) and set or scale the
  velocity, on every note clip of the selected tracks at once, as one undo step. A transpose stops where the highest
  or the lowest note reaches the end of the keyboard, so the notes keep their shape.
- **Parameter lanes in a note clip.** A note clip can carry lanes of device parameters (a filter sweep, a send level)
  that play with it and move, duplicate, split and loop with it; a track's own automation lane of the same parameter
  plays over them. Transport > Record Parameters into Clips makes a take on an armed note track write the parameters you
  move (a knob, a plugin window, a mapped controller) into the clip it records instead of the track: Transport > Clip
  Parameter Recording Mode picks how, as for automation lanes (Touch writes while the control is held and keeps the
  value between two touches; Overwrite and Latch write from the first move of a parameter to the end of the pass). A
  take of knob moves with no notes makes a clip with no notes. In the piano roll the PARAM chip of the lane area under
  the velocity lane shows the open clip's lanes on the time axis, scaled by the parameter's own range: click to add a
  point, drag to draw freehand, drag a point to move it, right-click or the eraser to delete it, Ctrl-click to switch
  ramp and step, THIN to clean the lane up. The arrows of the lane chip step through the clip's lanes, and + LANE adds
  a lane for the control you touched last.
- **Quantizing lengths and parameter lanes.** The Quantize panel has a **Note length** row (Off, or a grid from a quarter
  note down to a 32nd, a triplet or a bar) and a **Length strength**: every quantized note takes the nearest multiple of
  that length (at least one grid long), partway at less than 100 %, with its start quantized or not (a strength of 0
  for the start changes only the lengths). **Move param lanes** (on by default, next to Move controllers) carries the
  points of the clip's parameter lanes along with the notes that move: a point between a note's old start and its new
  one moves by the same distance, so a filter sweep stays with its note. Each is one undo step with the quantize. The
  Note Tools menu of the piano roll and of the clips has Quantize Length, which snaps the lengths to a quarter, an eighth,
  a 16th, a 32nd or a triplet and leaves the starts where they are.
- **Groove from an audio clip.** GROOVE FROM AUDIO CLIP in the Quantize panel measures the transients of the selected
  audio clip (a drum loop, a played part) against the song's grid, with the step and the number of slots set above it,
  and adds the result to the song's grooves under the clip's name. Use it anywhere a groove is used: Apply, the live
  groove of a clip, a lane or a track. An audio groove carries timing only (every velocity scale is 1); the clip is not
  changed, and a reversed clip is refused. One undo step.
- **Automation touch from the press.** While a take records, a Touch lane writes from the moment you press its control,
  not from its first change: a knob, slider or fader held without moving writes the value it showed, and the stretch
  ends when you let go. The same goes for a plugin's own controls (from the start to the end of its gesture), for a
  mapped MIDI control (from its first message until it stays still for half a second) and for the touch-sensitive
  faders of a surface (from the finger touching to the finger lifting). Latch starts at the press as well. The lane is
  held at the value the control shows from the press, so it does not fight the hand. A right click presses nothing, and
  bouncing is not affected.
- **Starting a pattern part-way.** A pattern clip (a clip of the Pattern lane of a step sequencer, a CV sequencer or a
  drum generator) can start its pattern at another step. Open View > Inspector, select the clip and set PATTERN OFFSET
  (0 to 63 steps; drag or scroll it, or double-click to type): while the clip plays, the device starts the pattern
  that many steps in, so a clip that begins on a bar line plays its fourth step first with an offset of 3. The offset is saved
  with the clip, moves, copies and splits with it, and is one undo step; the device's Step offset parameter can also be
  automated on a lane of its own, which then wins over the clips. At 0 everywhere a song plays and bounces as it
  always did. A project that uses an offset is project format 49 and cannot be opened by an older version, which says
  which version it needs; every other project still opens in a version 48.
- **Recording on several note lanes.** The header of a note lane after the first has a record dot: a ring when the lane
  is not armed, filled when it is, and a click on it arms or disarms the lane (Record to Lane in the track header menu
  does the same for the selected lane, and for lane 0). A take is written to every armed lane of the track. With
  exactly two lanes armed, Lane Split in the track header menu sends each note to one of them instead: No Split, Split
  by Key (the notes below the split point go to the lower lane, the others to the upper one) or Split by Velocity, with
  Lower the Split Point and Raise the Split Point to move the point (a semitone, or 8 for a velocity); the two
  headers show what each lane takes (`<60` and `>=60`). The rule belongs to the track: it is saved with the song, comes
  back when the song is opened and is one undo step.
  Settings > Workflow > Recording over clips has a third choice, Alt lanes: a loop recording writes each pass to a new
  note lane of its own, the lanes of the earlier passes muted and the last pass playing, in one undo step (a recording
  of one pass is written as in Replace, and a track without room for a lane per pass keeps its passes as takes).
  Groove Lane and Clear Lane Groove (track header menu) give the selected lane the groove chosen in the Quantize panel,
  at its strength, or hand the lane back to the track's, in one undo step. The groove is a setting of the lane, saved with
  it: every clip of the lane plays it, the clips added later too, and the notes are not changed. The most specific groove
  plays: a clip's own groove (Quantize panel, on a clip) wins over the lane's, and the lane's over the track's; they never
  add up.
- **Stacked audio lanes, Dub and Alt on audio tracks.** An audio track can have several lanes, like a note track: Add
  Note Lane, Rename Note Lane, Delete Note Lane, Mute Lane, Solo Lane, Record to Lane and Lane Colour in the track
  header menu work on them (on an audio track the lane they add is an audio lane), and
  each lane after the first has a header with its name, M, S and a record dot. The lanes play together (their sound is
  added in the track's channel before its strip) and takes and comping still work inside each lane. Dub and Alt
  (Numpad 3 and 6) work on armed audio tracks as they do on note tracks: Dub adds a lane and the next pass is recorded on
  it while the older lanes keep playing, and Alt does the same and mutes the lane of the last pass, so the new pass
  replaces it. A take is written to the lane that is picked when it starts, so a pass that is still being written when
  you press Dub lands on the lane it began on; an audio take goes to one lane, the first armed one. Audio files dropped or imported onto an existing audio track, and pasted audio, land on its selected lane. Each is one undo step
  with the recording. A project that has a saved lane split, a lane groove or several audio lanes (or a name, mute, solo
  or colour on an audio lane) is project format 51 and cannot be opened by an older version, which says which version it
  needs; every other project still opens in a version 50.
- **A timing offset for each MIDI input.** Settings > Audio > MIDI input timing offsets lists the enabled keyboard
  inputs, each with an offset in milliseconds; a click steps it through -50, -20, -10, -5, 0, +5, +10, +20 and +50 (a
  value written in `settings.json`, up to 200 either way, is kept). A positive offset places everything the port
  sends later, a negative one earlier, to make up for a controller that is slow or fast: it moves what the port
  plays and what a take records. Each port has its own offset, and a port is reopened when its offset changes.
- **The expression strip.** A note can carry its own pitch, pressure and timbre curves (the three MPE dimensions,
  recorded from an MPE keyboard or drawn here). Select a note that has curves, or run Edit Note Expression from the
  command palette for any note (it also works with several notes selected), and a strip opens beside it with a tab for
  each curve. Click empty
  space to add a point and drag a point to move it (Shift moves it finely, Ctrl snaps a pitch to a semitone); Alt-click
  or double-click a point to delete it; drag from empty space to select several points and move or delete them
  together; with the Pencil tool a drag draws the curve freehand. The pitch scale button steps through 48, 24, 12 and 2
  semitones either way. Apply copies the curve of the first selected note to the other selected notes, stretched to
  each one's length. Every gesture is one undo step. The curves go out as MPE: set the MIDI Out device to a lower or
  upper zone, or press MPE on the panel of a plugin that takes plain MIDI; plugins that take note expressions get the
  curves without it.
- **The mixer.** One strip per channel, with its sections (input, EQ, compressor, sends, pan and fader), the insert
  slots, the output choice, snapshots of the whole mix (up to 256) and groups that move several faders together. A
  group can sit inside another group (Put in group on a group's plate menu, or Mixer > Nest Group in Group): the outer
  group's level, mute and solo count for everything inside it, a group that plays into a bus feeds that bus into the bus
  of the group above it, and the console shows the groups inside a group right after it, set in by a bar for each
  level, with a fold arrow to hide or show them. Groups go eight levels deep; a group with an automation lane cannot be
  nested.
  **Sort Selected** (Mixer > Sort Selected, the strip right-click menu and the rack device right-click menu, with two
  or more channels selected) puts the selected channels in order by name ("Synth 2" before "Synth 10", the case
  ignored), by type (instruments, drum machines, audio tracks, effect returns, the rest, then by name) or by track
  order, and does the same for their devices in the rack and their tracks in the arrangement, in one undo step. The
  selected channels trade places among the places they hold: the others do not move, a device keeps its rack column
  and a track stays in its folder. A channel whose track is frozen stays where it is. A sort that changes nothing is
  refused.
- **The file browser.** The places on the left, the files on the right. It sorts by name, length or size, previews
  audio when you select a file, and goes back and forward like a web browser. All Locations lists the files of the
  library folder and of every bookmarked folder at once from an index kept up to date in the background (a drive that
  is not there keeps its files listed), so one search finds a file wherever it is. Space on a `.mid` row plays its
  notes. In the Devices section the right-click menu has Hide Device and Show Hidden Devices to keep the palette to the
  devices you use. A star or a tag on a built-in device works as it does on a file: the Favourites and tag places list
  it, and a star also puts it first in its group of the rack's device browser. Installed plugins are listed there too, next to the built-in devices, with the same Hide Device,
  Favourite and Tags (the stars and tags are the Plugin Manager's, kept by plugin id so a rescan keeps them); the
  Favourites and tag places list them as well, and a double click adds the plugin to the rack. Plugin Manager >
  Disable stays a separate switch. Settings > Workflow > Drop placement chooses whether dropped audio starts at the
  drop position, the playhead or the start of the song.
  Settings > Workflow > Warp mode on import picks the stretch mode of a clip that is warped on import (Beats, Tonal or
  Repitch), and Detect tempo on import switches the reading of the file's tempo (its metadata, or the length of its
  bars) off: with it off only Warp on import > All files warps, and at the song tempo. Settings > Workflow > Import
  destination chooses where File > Import Audio puts the files (the selected audio track and its selected lane, new
  tracks, or the selected track when there is one, which is the default) and Import position starts them at the
  playhead (the default) or at the start of the song.
- **Middle C naming.** Settings > Workflow > Middle C (note 60) is chooses C4 (the default) or C3 for the octave
  number in every note name: the piano roll keys and ruler, the note inspector, the zone and sample editors, the
  tuner, the piano keys, the note tools' Set Pitch entries and the MIDI mapping names. Typed note names in the note
  inspector are read the same way. The choice is a display preference kept in `workflow.json`; songs do not change.
- **Nudge by a tick.** In the sequencer and the piano roll `Alt+,` and `Alt+.` (`Opt` on macOS) nudge the selected clips
  or notes one tick left and right, as `Ctrl+Alt+Shift+Left` and `Right` (`Cmd+Opt+Shift` on macOS) always did. The
  legacy keys are unchanged.
- **Undo history.** The first time in a session that the undo history drops its oldest steps (past 1,000 steps or its
  memory budget) the status line says "Older undo steps were dropped to keep memory in check"; it says it once.
- **The rack.** Each device has a name, a fold button and its own controls. Hover a knob in Help Mode to read its
  range and what its device does.
- **Copying clips to another track.** Select a clip, copy it (Ctrl+C or the right-click Copy), select another track
  (its header) or click a lane of it, and paste (Ctrl+V): the clip lands on that track at the time it was copied from.
  Click a spot in a lane before pasting, or move the playhead after copying, and it lands there instead. Pasting again
  puts the next copy right after the last one. On the track the clip came from, a paste goes to the playhead, which then
  moves to the end of the copy, so repeated pastes lie end to end. Note clips paste on instrument tracks and audio clips
  on audio tracks; the other way round, the status line says so and nothing changes. Several clips from several tracks
  pasted on one track each go to a lane of their own kind and keep their distances in time. One undo step each.

## Help Mode

Help > Help Mode, or Shift+F1, switches it on and off (F1 alone opens the list of keyboard shortcuts). While it is on, a
Help panel sits above the status line and the song gives way to it. Point at a control and the panel shows:

- **The title and the text.** The name of the control and one to four sentences about it. A knob, a switch or a choice
  of a device shows its name, its range and unit, and a line about the device it belongs to.
- **The shortcut.** The key of the command the control runs, read from your keymap, so a rebound key shows.
- **More.** A link to the section of this documentation about it; click it to open the section in the built-in manual
  (see [Manual](#manual)). Nothing is sent anywhere.

Nothing is blocked: clicks, drags and keys work as usual, and the ordinary tooltips stay off while the mode is on. The
panel keeps the last control it explained while the pointer is over empty space or over the panel itself, so the link
can be reached. A control with no help text yet shows its tooltip text instead. The mode is not saved; each session
starts with it off.

## Manual

Help > Manual (Ctrl+F1, or Cmd+Alt+F1 on macOS) opens this documentation inside the app. It works offline: the text is
the same file the documentation on the project page shows, compiled into the program, so the two never differ. The
command palette lists every section as "Manual: <heading>", and the More link of Help Mode opens the manual at its
section.

- **The table of contents.** On the left, built from the headings of the documents: this one, and the keyboard
  reference after it. Click a row to go there; the wheel scrolls the list.
- **The page.** On the right: headings, paragraphs, bold and italic text, code, lists, tables and links between
  sections, drawn in the colours of the theme. A picture is shown as its description. Up and Down, Page Up and Page
  Down, Home and End, the wheel and the scroll bar move through the page.
- **Search.** Type in the field at the top: every word must occur in a heading, or in one paragraph, list item, table
  or code block of a section. The results are ranked: a heading that equals what you typed comes first, then headings
  that start with it, then other headings, then the sections where the words occur most. Each result shows a line
  around the match with the matched words in bold. Up and Down choose a result, Enter or a click opens it, and Esc
  clears the search (a second Esc closes the manual).
- **Back and Forward.** The two buttons left of the search field, or Alt+Left and Alt+Right, step through the places
  you have been, as in a web browser. A link, a row of the table of contents and a result each add a place.
- **Links.** A link to a section of the manual moves there. A link to a page the manual does not hold (the device
  reference, the other documents of the project) opens that page in the browser, the same single request to a fixed
  address that Help > Documentation makes. Help > Documentation still opens the project page.

Esc, a click outside the panel, or Ctrl+F1 again closes the manual.

## Devices

Every built-in device has a front panel in the rack, and the device browser lists them by kind: instruments, effects,
players and mixers. Help Mode explains a device's knobs, switches and choices: point at one to read its range, its unit
and a line about the device it belongs to. Plugins in the VST3 and CLAP formats sit in the rack the same way (see
[Plugins](#plugins)).

The reference of every built-in device is [DEVICES.md](DEVICES.md): its sockets, parameters, ranges, behaviour and
limits. It is long, so the manual links to it on the project page instead of holding a copy.

**Skins.** Every instrument and every built-in effect has three skins, optional front panels drawn for it. A skin changes
the look only: the controls stay where they are and the sound is the same. Right-click the device and choose **Skin**;
with several devices selected the choice applies to all that have that skin, as one undo step. The skin is saved with the
song, and a saved patch does not hold it. The skin you choose is remembered: the next device of the same type gets it, in
this song and in new ones (choose Standard to go back). For the devices you never chose a skin on, Settings > Interface >
**Skin for new devices** picks one among the skins several devices share. Songs you load keep what they have.

### Six-Op FM and the Wavetable Synth

**Six-Op FM** is an instrument with six operators. Each operator is a sine wave whose pitch is a ratio of the key you
play (or a fixed frequency) and whose output can bend the phase of another operator, which is what makes the
bell, electric piano and bass tones of frequency modulation. The Algorithm choice picks one of twelve ways to wire
the operators together, and Feedback lets operator 6 modulate itself. Every operator has its own level, velocity
sensitivity, key scaling (quieter on one side of middle C) and rate scaling (faster envelopes on high keys), and a
four-stage envelope made of four levels and four times: a note starts at level 4, rises to level 1, moves on to
levels 2 and 3 and holds there while the key is down, and the release goes to level 4. That is more than an
attack, decay, sustain and release: a tone can swell, dip and rise again. The device plays up to 16 voices (or one,
with glide), has a pitch envelope, an LFO and a mod wheel that opens the modulation index, and starts from a plain
two-operator init patch. The four-operator FM Synth stays in the browser as it was.

The Six-Op FM panel draws the routing. The diagram shows the six operators as boxes joined by lines, with a bar under
each one that reaches the output. Click an operator to switch it on or off, and click the arrows, the free space around
the boxes or turn the wheel to step through the twelve routings. Each operator has a row of its own: its On and Fixed
switches, ratio, fine, detune, level, velocity, key and rate scaling, and a picture of its envelope. Drag a breakpoint
of the picture up and down for its level and left and right for its time (a whole drag is one undo step), and
double-click it to put it back; Escape during a drag puts the values back. The same envelope values are knobs on the
back panel, with the algorithm choice, the voice settings and the CV trims.

The **Wavetable Synth** has three additions, all off by default so that existing patches sound the same. Each
oscillator can **morph between two tables**: choose a second table (Table B) and turn Morph from 0 (the first
table) to 1 (the second); the mod envelope and the LFO can sweep it, and the frame Position still moves through the
frames of both. A table you drop or draw can have **16, 32 or 64 frames** (the Table frames choice), so a long
sample or a long drawn sweep keeps more of its detail. And the table editor has **brushes**: the Brush button steps
through the pencil, a smoothing brush, a harmonic brush that draws a rounded curve and a noise brush that roughens
the frame near the stroke. With more than 16 frames the editor's list scrolls with the mouse wheel.

### The Graintable

The **Graintable** is an instrument with two sound engines in every voice, slot A and slot B, and a Mix knob that
crossfades between them (at 0 you hear A, at 1 you hear B, in the middle both). Each slot picks an engine.
**Grain** plays a sound as a cloud of short grains: move the Position through it, set the grain Size and Density,
add Spray for a random scatter or a Scan to drift through the sound, reverse some of the grains. **Wavetable** plays
one of the twelve tables of the Wavetable Synth at the pitch of the key, with the slot's Position moving through the
table. **Spectral** plays the spectrum of the sound frame by frame: held at one position it is a steady, glassy tone;
Spectral shift adds hertz to every partial, which makes it bell-like and inharmonic, and Spectral blur smears the
partials into a wash. **Pitch sync** is for a voice or an instrument that must keep its pitch while you scan through
it: it finds the pitch of the sound, starts one short grain for every period of the pitch you play and leaves the
vowel where it was; Pitch range says what kind of voice to look for.

Grain, Spectral and Pitch sync read a **source**, chosen per slot: the sample, or the audio you cable to the
device's inputs (Live). A new device starts with a built-in vowel pad as its sample, so it sounds at once; drop a file
on the device, or load one from the browser, to replace it (it is saved in the project like the Grain Sampler's). The
device keeps the last few seconds of its input, Live length says how much of it the engines read, and **Freeze**
stops the recording: the notes then keep playing the sound that was there at that moment, however the input goes on.
Each slot has its own Transpose and Pan, and the two slots can play the same engine with different settings. A filter,
two envelopes, two LFOs, an eight-slot modulation matrix, the mod wheel (which opens the spray), per-note expression
and up to 16 voices complete it.

The Graintable has a panel of its own. Slot A and slot B are two columns (the engine, the source and the table pick,
then the position, transpose and pan), with the Mix and Level between them and the live input at the right: a big
FREEZE button that lights while the input is held, and the Live length. Below them are the position views (below), the grain section, the pitch
sync range, the filter, the pitch and spectral sections, the two envelopes drawn as pictures and the two LFOs. A
control that no engine uses is dimmed (the grain section while neither slot plays grains, the table pick of a slot
that is not a wavetable, and so on); a dimmed control still works, it is just not heard. In an envelope picture, drag
the A, D or R point left and right for the attack, decay or release time; the D point also sets the sustain level when
you drag it up and down. A whole drag is one undo step, Escape puts the values back, and a double click on a point
resets it. The envelope knobs, voices, bend range, the mod wheel's spray and the CV trims are on the back panel next to
the sockets.

Under the two slots sit their position views, VIEW A and VIEW B, side by side. A view shows what its slot reads and
where: for a grain, spectral or pitch sync engine reading the sample, the waveform of the loaded sample (the built-in
sound when there is none); reading the live input, the peaks of the last seconds it heard, the oldest at the left and
the newest at the right, over the Live length; for the wavetable engine, the frames of its table side by side, the two
the position lies between lit. The line is the position, the shaded band round it the spray (as wide as the Spray
knob says), and, for the grain engine, a bar under the position as long as a grain is against the window, with the
grain size written at the top. Click or drag in a view to set the position of its slot: the whole drag is one undo
step and Escape puts the position back. The markers follow the knobs; a modulation moves the sound, not the drawing.
A slot whose engine is off dims its view. The peaks of the live input are only gathered while a view that shows them
is on screen.

### Physical Model

The **Physical Model** is an instrument that is made of two parts, a **resonator** and an **exciter**, that a key brings
together. The resonator is the thing that rings, and the key tunes it: a **String** (a waveguide, with a Decay, a
Brightness and a Stiffness that makes the higher partials run sharp), a **Struck bar** (twelve modes, with a Bar
tuning of a free bar, a marimba bar, a bell or the harmonic series, and a Material that goes from wood, whose upper
partials die at once, to metal, which rings) or a **Pipe** (a Reed pipe, closed at one end, or a Flute, open at both
ends). The exciter is what sets it going: a **Pluck** or a **Strike** (a mallet; the Position says where it lands and
the Hardness how sharp it is), a **Bow** (the friction between the bow and the string, with a Bow pressure and a Bow
speed), a **Breath** (on a pipe the reed or the jet, with a Breath pressure, noise and a stiffness; on a string or a bar
a noise it rings with) or the **Input**, the sound you cable to the device's audio inputs, which makes the resonator
of every key you hold ring with it.

A bow, a breath and the input go on sounding while the key is held, rising over the Attack, and the pressure of the key
(a channel pressure, a key pressure or the pressure of a note) adds to the bow pressure and the breath pressure, so a
swell on a key is a crescendo. When you let go the **Release** is the damper: the sound falls away in at most that
time, and a long Release lets it ring. A Body (the bodies of Plucked Strings) colours the sum, up to 16 Voices play at
once with the oldest taken when they run out, a note's tuning bends its pitch and its slide moves the strike. The
resonator and the exciter are read when a note starts, so you can change them between notes. The device uses its own
panel, with a section for what each part needs.

### Pitch Correction

**Pitch Correction** tunes a voice or a single-note instrument while it plays. It listens to the pitch of its input,
finds the nearest note of a scale and moves the sound there, keeping the vowel (the formants) where it was so the voice
does not turn into a cartoon. Choose the scale and root on the device, or take it from the song: Scale source offers
the song's key, the tones of the chord that plays at that moment, or one of the song's named scales. Notes you send to
its note input take over: hold one note and the voice is pulled to it (in whichever octave is nearest), hold a chord
and the voice picks among its tones; let go and the scale applies again. Retune speed is how fast the correction
arrives (the left end is the hard, instant effect, the right end lets the pitch glide into each note), Amount scales
the whole correction, and Humanize keeps the natural movement of the voice: at 0 the pitch is flattened onto the
note, at 1 only the centre of each note is moved and the vibrato stays. Formant at its full value keeps the vowel;
lower it and the vowel follows the pitch. Range says what you are tuning (low voices and basses, most voices, or high
voices and instruments): the lower the range, the more sound the device needs to see before it can act, so the
latency grows, and the device reports it to the song so that everything stays in time. Breath, consonants and silence
pass through unchanged.

The **Pitch Shifter** has two more qualities, Voice and Studio, that keep the vowel of a voice where it was while the
pitch moves, which is what stops a shifted voice from turning into a chipmunk or a giant. Keep formants (on by
default) holds the vowel in place, and Formant shift moves it on its own, up or down, with or without changing the
pitch. Voice is for a single voice or instrument and has the same ranges, and the same latency, as Pitch
Correction; Studio works on anything, a chord or a whole mix included, and always has a latency of one frame, about
43 ms. Both report their latency to the song. Fast, Balanced and Smooth work as they always did and ignore these
controls.

The **Vocoder** has a second engine next to its bands. Mode switches between Band (the classic channel vocoder,
unchanged and the default) and Spectral, which works on the spectrum itself: the spectrum of the carrier is shaped by
the spectral envelope of the modulator, the outline of its spectrum that holds the vowel of a voice. Resolution
decides how much of that outline is kept (low for broad, vowel-like shapes, high to follow the finest detail), and
Formant shift moves it up or down, up to an octave each way, without moving the pitch of the carrier. Attack and
Release smooth the envelope from one moment to the next; the band controls and Hiss do nothing in this mode. The
spectral mode delays the sound by one frame, about 21 ms, and reports it to the song so that everything stays in time
(the dry part of Mix is delayed with it). The Band mode has no latency, and a patch from before sounds as it did.

## Launcher

The Launcher is a second way to make music next to the arrangement: a grid of looping clips that you start and stop
live, and that can be written into the arrangement. View > Launcher (F10) shows it where the rack is, with the
arrangement still below it; the same command hides it again. While the rack is not in the main window the launcher
takes the lower pane instead.

- **The grid.** Each note or audio track is a column, in the order and the colours of the arrangement's track list; each row is
  a scene. A slot holds one clip: its name, a small picture of its notes or waveform and a play triangle. The scene column on
  the right has a launch button and the scene's name (double click to rename it); the row under the grid has a stop
  square for each track and STOP ALL. A slot that plays has a bar along its bottom edge that follows the loop, and a
  slot that waits for its moment is outlined and blinks. Slots belong to note tracks and audio tracks.
- **Making clips.** Double click an empty slot to make a one-bar note clip and open it in the piano roll; double click
  a clip to open it. Drag a slot to another to move it, with Ctrl (Cmd on macOS) held to copy it. The right-click list
  of a slot renames it, colours it, sets its loop length (1 to 32 bars), sets its launch quantize and duplicates or
  deletes it; the list of a scene inserts, duplicates and deletes scenes. Edit > Copy, Cut, Paste, Duplicate and Delete
  work on the slot under the cursor. View > Launcher > Clip to Launcher puts the selected arrangement clip into the
  slot of its track at the cursor row, and Launcher Clip to Arrangement puts the clip under the cursor at the
  playhead.
- **Launching.** Click a slot's triangle, or move the cursor with the arrows and press Enter; Shift+Enter, or the
  triangle in the scene column, launches the whole scene. A launch waits for the next boundary of the launch quantize
  (the button on the right of the top bar cycles it; View > Launcher > Launch Quantize lists it; None, 1/16, 1/8, 1/4,
  1/2, 1 bar, 2 bars or 4 bars, 1 bar by default; a slot can have its own) and the boundaries are exact through tempo
  changes and meter changes. The clip then plays from its own start and loops. If the transport is stopped, launching
  starts it from where it stands; a position on a bar line launches at once.
- **Launching over the arrangement.** While a track plays a slot, its arrangement clips are silent. The track plays its
  arrangement again when its slot stops (the stop square under the track, or Stop All Clips: both wait for the launch
  quantize) or at once with BACK TO ARRANGEMENT, which is lit while any track plays a slot. With Scene Stops Empty
  Tracks on (the default) a scene launch also stops the tracks that play a slot and have none in that row. Notes that
  are on when a slot stops or another starts are released.
- **Record Launches.** Switch RECORD LAUNCHES on (or View > Launcher > Record Launches), then press Record. Everything
  you launch from then on is written into the arrangement when you stop: each launch becomes a clip of the slot's notes
  at the song position where it really started, as long as it played, looped when it ran longer than the slot. The
  whole pass is one undo step. No track needs to be armed; with armed tracks the notes you play are recorded as usual
  next to it. Press BACK TO ARRANGEMENT afterwards to hear the recording.
- **Audio and drags.** An audio slot holds an audio clip (its file, gain and fades) and plays it unwarped, looped over
  the length of the slot. Drop an audio file on an audio slot, or a MIDI file on a note slot, to make its clip; drag an
  arrangement clip onto a slot to copy it in, and a slot onto an arrangement lane to write a clip there.
- **Not done yet.** Warped audio in slots, launching from a MIDI controller, follow actions, and scene tempos that
  change the song tempo. The notes of a launched slot go to the track's instrument like any other notes, so a MIDI
  keyboard still plays it.

## Key and chords

The song can have a key and a chord lane. The rest of the app follows them: the piano roll, the browser, new chords
and a few tools. They change how the song sounds only through the devices you ask to follow them (below).

- **The song key.** A root and a scale (major, minor, the modes, the pentatonic scales and the others of the piano
  roll; never chromatic). Click the Key field in the transport bar, or choose Transport > Song Key..., to open the
  picker and set it. The field shows the key at the playhead, so it also shows a key change once you pass one. On a
  narrow bar the field drops out and the "..." list has a Song Key... row.
- **Key changes.** The Key lane (View > Lanes and Markers > Key Lane) sits above the tracks, under the tempo and
  energy lanes. A click on the empty lane adds a key change at the snapped time, with the key already in effect
  there; a double click opens the picker on it (or a new one) so you can choose another. Drag a tag to move it. The
  tag at the start is the song key. The key at a time is the last change at or before it, else the song key.
- **The chord lane.** View > Lanes and Markers > Chord Lane. A click on the empty lane adds the tonic chord of the key
  there (minor in a minor key), one bar long or less when the next chord is near; keep the button down and drag to set
  the length. Drag a chord to move it, drag its right end to resize it, double click it to change it. Chords never
  overlap: a move or a resize that would run into the next chord stops short. Escape puts a drag back, and every
  gesture is one undo step. The right button on a chord or a tag lists Delete and Copy; on the empty lane it lists
  Add Here and, after a Copy, Paste. Paste Chord (Ctrl+Alt+V in the arrangement, or the command palette) puts the
  copied chord at the playhead.
- **Hearing a chord.** A click on a chord plays it for a moment through the instrument of the selected note track, or
  a small built-in voice when none is selected; picking a chord in the picker plays it too. It is silent while the
  song plays. Turn it off with Play Chords on Click in the chord lane's right-click list.
- **The picker.** The Root row, the Quality rows (or the Scale rows for a key) and the Bass row pick a chord with the
  mouse. The Chord field takes a symbol: a root letter (A to G, either case) with a sharp or a flat, a quality such as
  m, min, -, maj7, M7, 7, m7b5, dim, dim7, aug, sus2, sus4, 6, m6, 9, maj9, m9, add9, 11, 13 or 5, and an optional bass
  note after a slash: Am7, F#m7b5, Bbmaj7, Dsus4/A, C/G. The buttons and the field follow each other, and a symbol it
  cannot read is explained under the field while Apply waits. Remove deletes the chord, the key change or the song key.
- **The piano roll follows the key.** A clip that has no scale of its own shows the scale of the song key at the clip's
  start: the scale highlighting, snap to scale and the fold work with it, and the scale bar shows it. A scale you set
  on the clip still wins. A new note clip has no scale, so it follows the song until you give it one.
- **Follow song key.** The piano roll's Scale menu has a Follow Song Key check, on for every clip. Turn it off and the
  clip is neither highlighted nor snapped by the song key, with no scale of its own to take its place (a scale you set
  still counts). It is one undo step per click, and it only changes the editor: the devices that follow the song key
  (Key & Chord, the CV Quantizer) keep following it for that clip's notes, because a note that reaches a device does
  not say which clip it came from.
- **Chords in the piano roll.** The Chord Stamp menu has Song Chord: the pencil drops the chord of the chord lane at the
  place you draw (a single note where the lane has no chord), with its bass note below the chord. Fit Notes to Chords
  (in the Chords menu) moves each selected note that falls outside the chord at its position to the nearest chord
  tone, a tie going down, and never onto a note that is already there. The moved notes show first as outlines, with
  Apply and Cancel in a bar at the top of the roll (Enter applies, Esc cancels); Apply is one undo step.
- **Devices that follow the song.** Key & Chord can take its scale from the song key (Scale Source: song, key changes
  included) and its chord from the chord lane (Chord Source: song chord): Follow stamp plays the lane's chord near
  any key you press, Follow snap moves each key to the nearest chord tone, and Retrigger re-voices the keys you hold
  when the chord changes. The Arpeggiator's Source plays the lane's chord (song chord) or snaps the held keys to it
  (held + song chord); with Gate by Keys off it runs by itself whenever the song plays a chord, from Chord Octave.
  The CV Quantizer can quantize to the song key. A device that follows shows a SONG tag with the chord or key at the
  playhead. Bounces sound exactly like playback.
- **Chords from a MIDI file.** Importing a MIDI file as a song also reads the chord symbols written in it (text,
  lyric or marker events such as Am7 or C/G, each lasting until the next) into the chord lane, and its key signature
  as the song key when the song has none, all in the import's one undo step. File > Import > Detect Chords from Notes
  (off by default, kept until you quit) adds a guess for a file that names no chords: per beat, each pitch class counts
  by how long and how loud its notes sound, matched against the same chord shapes as Detect Chords from Audio, with the
  lowest note as the bass. Chord symbols written in the file always win over the guess.
- **Detect Song Key.** Transport > Detect Song Key reads every note clip and sets the key it finds, as one undo
  step: the longer a note, the more it counts. The status line says how clear the answer was; Undo puts the old key
  back. It is a guess, and it only finds major and natural minor. A song with no notes but with audio clips is read
  from its audio instead, and Transport > Detect Key from Audio always listens to the audio: the selected audio clips,
  or every audio clip, at most ten minutes of it, on a worker.
- **Detect Chords from Audio.** Select audio clips (or set the loop over the part you want) and choose Transport >
  Detect Chords from Audio..., or the same item in the right-click menu of an audio clip. The program listens on a
  worker (CANCEL stops it) and opens a panel with the chords it heard drawn over their bars; a chord it is unsure of
  is dimmed. CHANGES lets a chord change on every beat, every half bar or every bar; CHORDS picks Simple (triads only)
  or Full (sevenths and sixths too, when they are clearly there); SLASH CHORDS adds the bass note when it is not the
  root (C/G). Each change shows at once, without listening again. REPLACE IN RANGE puts the chords over the span the
  clips cover, replacing the chords there; FILL GAPS ONLY keeps the chords already in the lane and fills the gaps.
  When the song has no key, a check box also sets the key the audio points to. It is one undo step either way. It
  works best on a clear piano, guitar or pad part; drums and a busy mix make it guess more, and a recording a little
  sharp or flat (A = 432, say) is heard true.
- **The browser.** Type key:song in the file browser's search to see the loops tagged with the song key (the factory
  loops carry a tag such as A minor). A song without a key filters nothing. key:minor finds the tags with that word.
- **Saving.** The key, the key changes and the chords are saved only when set, as optional fields that an older
  version of the program drops with a warning (project format 45).

## Audio to notes

Audio > Audio to Notes... turns the selected audio clips into note clips, on a new track or on the selected note
track. MODE picks what to listen for: Pitched (one voice), Drums, or Polyphonic (chords), which follows a piano or a
guitar part with several notes at once. VOICES AT ONCE caps how many notes sound together (1 to 6, 4 by default), and
the sensitivity, the shortest note and the note range work as for a single voice. Polyphonic notes are a sketch to
edit, not a transcription: a dense mix, a distorted guitar or two notes an octave apart can lose a note or add one.

## Stem separation

Right-click an audio clip and choose **Separate Stems** (also in the command palette, `audio.separate_stems`, with no
default key) to split it into vocals, drums, bass and everything else. Select one audio clip first. A dialog asks how
to separate it (see below) and which stems to make (all four are checked) and whether to **Mute the original clip** (on). Each stem becomes a new audio
track right under the clip's track, named after the clip ("Verse Vocals", "Verse Drums"...), with a copy of the clip
at the same place that has the same offset, gain, fades and warp but plays the stem's file; the four stems add up to
the clip where the models hear anything. The whole is one undo step, and the stem files go into the project's audio
folder like any rendered audio.

- **Two methods.** The dialog offers **Built-in (fast)**, the default, and **Spleeter 4-stem (download, ~146 MB)**.
  Your choice is remembered. The built-in split needs nothing; the model is optional and is asked for once.
- **The built-in split.** It is a fast signal-processing split, not a learned model, so there is nothing to download
  and nothing leaves your computer. The drums are the percussive part of a harmonic/percussive split, the bass is the
  harmonic part below about 150 Hz, the vocals are the harmonic part above that which sits in the centre of the stereo
  image, and other is what is left, so the four stems add up to the clip. The dialog says "Signal-processing split:
  expect some bleed between stems."
- **The Spleeter model (optional).** A learned separator made by Deezer Research, with cleaner stems than the built-in
  split (the kick stays out of the bass, a centred guitar out of the vocals) at the price of a one-time download and
  more time. The first time you choose it and press **Separate**, a dialog says what is downloaded (Deezer's own
  `4stems.tar.gz` of the Spleeter v1.4.0 release, unchanged), from where (GitHub, `github.com/deezer/spleeter`), how big
  it is (about 146 MB, kept in the app data folder under `models/spleeter-4stems/`), its licence (MIT, quoted as its
  authors state it: their paper says the source code and pre-trained models are distributed under a MIT license, their
  README that the code is MIT-licensed) and that the models were trained on Deezer's internal data, whose terms are not
  published. **Download** fetches it with a progress bar and **Cancel** (nothing stays on disk after a cancel or a
  failure) and then separates; **No** keeps the built-in split. Nothing is fetched before you press Download and
  nothing about you or your music is sent. The file is checked against its size and checksum after the download and
  before every use; a damaged file is not used and the dialog offers to download it again. The model cannot be fetched
  by anything else than that button.
- **What the model does and does not do.** It hears up to about 11 kHz: what is above (cymbals, air) is not separated
  and stays in the Other stem, which is the mix minus the other three, so the four stems still add up to the clip. The
  result differs a little from one computer to another (it is not bit for bit the same), but a project never runs the
  model again: the stems are audio files. It is slower than the built-in split: a 3-minute song takes about 13 seconds
  (plus 1.5 seconds to load the model) with its four networks on four threads on a 16-core desktop in a release build,
  and about 33 seconds on one thread. It needs about 0.9 GB of free memory for a 3-minute song; it runs the four
  networks one after the other when memory is tight, and says so and stops when less than about 0.7 GB is free. The
  progress bar and Cancel work as for the built-in split, Cancel taking effect within one patch of about 12 seconds of
  music.
- **Speed and memory.** It runs on a worker with progress and Cancel while the song keeps playing. A 3-minute stereo
  song takes a few seconds in a release build; the work is done in pieces of 20 seconds, so a long file does not need
  more memory for the separation. The same clip always gives the same stems.
- **Limits.** Expect bleed: a kick leaks into the bass, a snare tail or a hi-hat into other stems, a centred guitar or
  synth into the vocals, and reverb tails are shared between stems. A mono file has no stereo image to tell the voice
  from the rest, so its vocals are only the 200 Hz to 5 kHz band, at a lower weight (the dialog says so). The whole file
  of the clip is separated, not just the part the clip plays. A mono file gives mono stems; with more than two channels
  the first two are used. A clip on a frozen track is refused, and so are several clips at once.

## Bouncing channels and clips

- **Bounce Channels to Tracks.** Select channels or buses in the mixer, then Mixer > Bounce Channels. Each selected
  strip is rendered over the whole song (plus the tail while Freeze with Tail is on) into a clip on a **new audio
  track** right after the strip's own track, named after it ("Lead (bounce)"). The check item **Mute Originals** (on by
  default, kept for the session) mutes the bounced channels and buses in the same undo step as the new tracks, so the
  song sounds the same right after and one undo brings the originals back; switch it off to keep them playing, and a
  strip that was muted already is left as it is. The three items
  choose the signal: **Bounce Channels to Tracks** takes the strip as it sounds (fader and pan applied),
  **(Before Fader)** takes everything the strip does except its fader and pan (its inserts, dynamics, EQ, parallel
  compressor and width are in), and **(Dry)** takes the channel's source before the strip. A bus has only the first
  signal. The render is the one of Export Stems, on a worker with progress in the status line and Cancel Freeze to stop
  it, so a bounced strip is the same audio as its stem, to the bit, with the plugin sandbox on or off (the clip is raised by 3 dB to cancel the centre pan of its new channel, so the track plays at the level of the stem). A strip that
  makes no sound is left out and named; all the new tracks are one undo step. A tempo or meter edit while it renders
  throws the render away.
- **Bounce a clip to a sample.** Track > Bounce > **Bounce Clip to Sampler** renders the selected clips of a track
  through its instrument and inserts (as Bounce in Place does) into a sample: the selected sampler of the rack takes it
  as a new zone, and with none selected a new sampler is added with the sample on its keyboard, in one undo step.
- **Bounce a clip to a file.** Track > Bounce > **Bounce Clip to WAV File...** writes the same render to a 32-bit float
  WAV file on disk (nothing is added to the song).
- **The tempo in exported files.** A WAV file from Export Song, Export Loop or the stems carries the tempo at the
  start of the range, the number of beats when the range is a whole number of them, the meter and the key in the `acid`
  chunk; an AIFF file carries them in a `basc` chunk and a note such as `120 BPM`. A sampler or an editor that reads
  those chunks offers the file at its tempo, and importing the file in Atomik Rack finds the tempo again (and warps the
  loop to the song). FLAC files carry no tempo.
- **M4A files.** An M4A file (AAC or Apple Lossless) imports like any other audio file, from the Import dialog, a drop
  or the browser.

## Vocal mode

The audio clip editor (double click an audio clip, or F8) has a Vocal mode for a clip of one voice at a time: a
singer, a bass, a lead. Press VOCAL in its toolbar, or 3.

- **The notes.** The editor listens to the clip and finds its notes; the footer shows how far it is and CANCEL (or
  Escape) stops it. This is not saved: it is done again when the clip opens, and quickly for a clip it has just seen.
  SENS - and + find fewer or more notes. A clip with no clear pitch (drums, noise, a chord) says "No pitched notes
  found in this clip".
- **The grid.** The waveform becomes a grid of semitones with piano keys on the left, dimmed behind the notes. When
  the song has a key, its scale is lit. Each note is a bar from its start to its end at its pitch, with the pitch
  curve through it: the original faint, the result bright.
- **Select.** Click a note; Shift+click adds or removes one; drag on the empty grid to draw a box. Ctrl+A selects all.
- **Move the pitch.** Drag a note up or down: the selected notes move by whole semitones. Hold the alternate-tool
  key (Alt, Ctrl on macOS) to move them freely, in cents. Escape during the drag puts them back.
- **Move in time.** Drag a note sideways: two warp markers are pinned at its start and end and moved together, so
  the note moves and the audio on both sides stretches. A clip without warp has it switched on at the song tempo.
- **CORRECT** brings the centre of each selected note to the nearest semitone; with **SCALE** on and a song key, to
  the nearest note of the scale. **FLATTEN** straightens the pitch drift of the selected notes by the amount beside
  it (drag the number up or down, 100% makes a straight line); a vibrato is kept. **RESET** removes the edits of the
  selected notes, or of every note when none is selected. Each is one undo step, and so is each drag.
- **The footer** names the first selected note (E3, say) with its distance from the nearest semitone in cents, before
  and after the edit, and its drift.
- **The sound.** The edits are pinned to the audio, so they stay with their notes when the tempo or the warp markers
  change, a split keeps each in the piece that holds the note's start, and a join keeps both. The clip is rendered
  with them in the background (the clip shows CALC meanwhile and plays without the edits until it is done); the
  bounce, Bounce in Place, Freeze and Export always hear them. The shift keeps the voice's character (its formants):
  it works on one note at a time, so it suits one voice and not chords.
- **Saving.** The edits are saved with the clip, as an optional field that an older version drops with a warning
  (project format 45).

## Comp mode

A clip that has several takes (loop recording, or recording over a clip) keeps them in a take group, and the
arrangement shows the comp strip under the lane. The audio clip editor has the same comp in a larger and exact view:
open a take or the comped clip and press COMP in its toolbar. The comp lane at the top shows which take plays where (a
gap is silence), and under it each take has a lane with its waveform, the newest on top; the parts of a take that the
comp plays are tinted.

- **Hear a take.** Press on a take's lane to hear that take from the pointer until you release, as it is in its file.
  Nothing changes.
- **Choose.** Drag on a take's lane to put the dragged range of that take into the comp. The cut gets a crossfade,
  10 ms to start with; XFADE - and + change its length for the next ones (the comp strip of the arrangement sets the
  crossfade of an existing cut). The range stays selected.
- **Keys.** Up and Down move the selected range to the take above or below; without a range they move the selected
  lane. Click the comp lane to select the stretch that plays there. Escape during a drag chooses nothing.
- **Flatten Comp.** FLATTEN COMP renders the comp to one new audio file in the project's audio folder and replaces the
  take group by one clip of it, in one undo step. The render is made in the background (the same one Join Clips of
  different files uses) with each take's gain, fades and envelope and the crossfades at the cuts, before the track's
  insert effects. The takes go with the group: undo brings them back.
- Every choice, and Flatten Comp, is one undo step. Comp mode needs audio takes: a group of note takes says so.

## Keep formants

The Overview mode of the audio clip editor has three controls for a clip warped in the Tonal mode (set the mode in the
warp panel). They are saved with the clip, and a bounce, Bounce in Place, Freeze and Export hear them.

- **KEEP FORMANTS** keeps the spectral envelope of the sound (its formants, the character of a voice or an
  instrument) where it was while the clip is transposed, so a transposed chord or a whole clip does not turn into a
  chipmunk or a giant. It works on any material, where the Vocal mode's shift needs one voice at a time.
- **SHIFT** moves the formants on their own, up to 12 semitones either way, with KEEP FORMANTS on: a deeper or a
  brighter voice at the same pitch.
- **STEREO LINK** keeps the phase between left and right while the clip is stretched, so the stereo image stays. It is
  off for clips made before it existed, so their sound does not change.

The envelope is moved in the rendered buffer. While the buffer is still rendering, the live preview plays the clip
with the formants moving with the pitch, as before.

## Meter panels

Click the small **FFT** button in the top right corner of the name plate of a channel, a bus or the master in the
console to open its spectrum panel (click it again to close it; the button is lit while a panel of that strip is
open). Right-click the button for the spectrum or the phase meter. The menu of a strip or a plugin device in the rack
has **Show Spectrum** and **Show Phase Meter** too. A panel with the drawing of the analyser devices opens over the
window; nothing is added to the song. It shows the strip's output after its fader (a plugin device: its output after
the bypass), you drag it by its title, you can open several, and it closes with the strip or device it belongs to.
Drag the grip in its bottom right corner to make it larger, or press the square beside the close cross (or
double-click the title) to fill the window; the same again puts it back. Panels are not saved.

- **Spectrum.** The SIZE arrows step the FFT from 1024 to 65536 points: larger shows more detail and moves more slowly.
  With the pointer over the plot, a readout shows the frequency, the nearest note and the level there. **HOLD** keeps
  the peaks as a thin line that falls slowly; click the plot to start it again. A larger panel draws a finer trace,
  more frequency labels and the dB scale.
  The **REF** button opens a list: another strip, or the reference track, drawn as a second curve over the trace so
  the two can be compared. The reference track is drawn at the level it is heard at (the matched gain and the trim).
  The Spectrum device has the same REF button on its plot, and keeps its choice in the project.
- **PRE and POST.** The chip beside the size arrows taps the strip before its fader (PRE) or after it (POST, the
  default), so you can see what the fader does. A plugin device is tapped before the plugin or after it.
- **Large sizes.** The two largest sizes need more history than a strip keeps: the first time a panel picks one, the
  strip gets a 1 MiB buffer for it, and a window that has not filled yet shows what it has.
- **Phase meter.** The goniometer of the newest frames, the correlation as a bar and a number, and the level of each side.
- **Cost.** A strip only writes what the panel reads while a panel is open; with none open the audio thread does nothing
  extra, and a bounce is the same to the bit.

## Reference tracks

Mixer > Reference holds up to 16 reference files per song, one key to switch between the mix and the selected
reference, and the References and Decision Zone panel. While you listen to a reference that follows the playhead, moving
the playhead moves the reference to the same song position, and so does the jump back at the end of a loop while the
song plays with the loop on; a reference with its own start (Start at Playhead Position) stays where it is.
The **TRIM** row of the panel adds up to 12 dB either way to the matched level, 0.1 dB a
click (1 dB with Shift), and is saved with the reference. **MATCH OVER SELECTION** measures the loudness of the mix and
of the reference over the time selection (or the loop, when nothing is selected) and sets the matched level from them; turn
Match Reference Level off and on to go back to the slow match of the loudest section.

## Webcam control

The webcam can turn a knob: click a knob, slider or fader (on a rack panel, in the parameter pane, on a console strip
or in a plugin's own window), pinch your thumb and index finger in front of the camera and twist your wrist like a
knob. The last control you pressed is the **camera target**: it carries a small lens and a ring while the camera is on,
it is view state (never saved with a project) and deleting its device clears it.

- **Turning it on.** The CAM button of the transport bar (when the bar has room; the `...` menu has it too), View >
  Panels > Camera and the `camera.toggle` command (no default key). The camera is off until you do, and it is off
  again when you turn it off, when you quit and on any camera error. The first time, the hand models are missing, and
  a dialog says what is downloaded (two files, 7.8 MB), from where (the host name), that nothing about you or your
  computer is sent and that camera pictures stay in memory. Nothing is fetched before you press Download; it shows
  the progress, Cancel stops it and a failure says why with Retry. The files are checked against a checksum, and a
  failed or cancelled download leaves nothing behind. Settings > Camera > Delete downloaded models removes them.
- **The gesture.** A pinch opens a gesture, every twist turns the target, and letting go closes it: it is one undo
  step, Touch automation writes while the fingers are together, and it works exactly like a MIDI controller mapped to
  the control. A twist turns the target by its angle over **Twist for full range** (30 to 360 degrees, default 150) of
  its range; with **Fine control by distance** (on by default) a hand close to the camera turns it half as far
  and a far hand all the way. A stepped control moves one step for each step width of twist, and a step is only taken
  back after a whole step width the other way, so a trembling hand does not make it flicker. With no target a pinch
  says "Click a knob first".
- **The camera as a MIDI controller.** Settings > Camera > **Mode** picks what the hands do: **Turn clicked knob** (the
  default, above), **MIDI controller** or **Both**. In the MIDI controller mode the camera is an input named
  **Camera** that MIDI Learn can map to anything it can map today (a device or plugin param, a mixer control, the
  tempo, a transport key or a command): arm a control as usual, then move your hand. Its messages never leave the
  app; they take the same path as a hardware controller (MIDI Learn, the MIDI Mappings list, macros, modulation
  through a mapping). A mapping learned from the camera is saved like any other, shows as "Camera, right hand twist"
  with its message under it, and listens to the camera only: a hardware controller sending the same number on the same
  channel does not drive it, and the camera does not drive a mapping that listens to a hardware port or to any port.
  The controls are fixed: the right hand sends on channel 1 and the left hand on channel 2 (the preview shows the
  hand and its channel).

  | Control | Message |
  | --- | --- |
  | Twist while pinched | Relative encoder, controller 20 (two's complement), an endless knob with a ratchet |
  | Pinch | Note 60, on when the fingers meet and off when they open |
  | Palm height | Controller 21, 0 to 127 over the middle 80% of the frame, the top is 127 |
  | Palm left and right | Controller 22, the same range; moving your hand to the right (in the preview) raises it |
  | Hand closeness | Controller 23, from a far hand (0) to one near the camera (127) |
  | Open palm | Note 61, all four fingers extended and the thumb clear of the index finger for 300 ms |
  | Fist | Note 62, all four fingers curled for 300 ms |
  | Thumbs up | Note 63, a fist with the thumb standing up above the knuckles for 300 ms |
  | Point | Note 64, the index finger up and the other three curled for 300 ms |
  | Peace | Note 65, the index and middle fingers up and the other two curled for 300 ms |
  | Swipe left, swipe right | Notes 66 and 67, on and off at once: the palm sweeps half a frame height sideways in 400 ms (left and right as the preview shows them) |
  | Two-hand pad | Controllers 24 (left and right), 25 (height) and 26 (spread) on **channel 3**, while both hands are pinched |

  A learned twist is made an endless encoder (one full turn of the twist setting sweeps a mapping's whole range at the
  default encoder step). The controllers send only when their value moves by a step of 1 or more, at most 60 times a
  second each, from a smoothed palm position; when the hand is lost they hold their last value (there is no jump to 0)
  and the notes end. **Both** turns the clicked knob with the pinch and twist and sends the other controls; the twist
  controller is then not sent, so one gesture never drives two targets. With MIDI Learn armed (Learn mode, or LEARN
  MIDI in a plugin window) the camera sends all its controls whatever the mode, a pinch turns no knob, and the preview
  says so, so you can learn a control without switching mode. In the MIDI controller mode the preview shows six small
  bars with the live values (twist, height, left and right, closeness, pinch and palm).
- **The two-hand pad.** Pinch with both hands: the middle between the hands is an X/Y position and the distance between
  them a third axis. In **Turn clicked knob** mode the pad turns the last **two** knobs you clicked, the older one with
  the left and right movement and the newer one with the height, each from where it was when you pinched (moving your
  hands across 80% of the picture sweeps a whole range), so you can sweep a filter's cutoff and resonance together. The
  whole two-hand gesture is one undo step. With fewer than two knobs clicked the indicator says "Click two knobs first".
  In **MIDI controller** mode the pad sends controllers 24 to 26 on channel 3 ("both hands", in the table above):
  absolute, at most 60 times a second each, holding their last values when you let go. In **Both** mode the pad turns
  the knobs and sends only its spread. The preview shows an X/Y crosshair, with a ring as wide as the distance between
  your hands, while the pad is active.
- **Gestures that run commands.** The camera knows a small fixed set of gestures: **fist** (all fingers curled), **open
  palm**, **thumbs up**, **point** (index finger up), **peace** (index and middle fingers up) and **swipe left or
  right**. Settings > Camera > **Gesture commands** says which command each one runs, for either hand, the left or the
  right: pick any command from the list (it has a search field, like the keyboard shortcuts), or None. **The table is
  empty by default, so nothing happens by surprise.** **Suggested** fills in fist = Stop, open palm held for a second =
  Play and thumbs up = Record; **Clear** empties it. A gesture runs its command once each time you make it (hold the
  pose for 300 ms; the open palm for a second) and again only after your hand has changed pose; no gesture runs within
  half a second of another command, and none runs while you pinch. A command runs exactly as the key bound to it would,
  with the same confirmations, and a command that does not apply in the current view says so in the status line. The
  gestures also arrive as notes (62 to 67, in the table above), so MIDI Learn can map them too.
- **For this project only.** In Settings > Camera, **Use for this project only** keeps the mode and the gesture table
  in the open project instead of in your settings: while it is on, those two settings edit the project's copy, other
  projects and your settings are untouched, and turning it off goes back to your settings. It is saved with the project
  (an optional field, so older builds open the project and ignore it) and is one undo step.
- **Notes and tracks.** The camera is a controller, not an instrument: a note track that listens to all inputs never
  receives the pinch and open palm notes, and you can map them to a toggle or a command. To play with them on purpose,
  turn on **Camera notes play the selected instrument** in Settings > Camera: they then play the selected instrument
  (and record on an armed track) like a keyboard, unless a mapping that consumes the note took it. Controllers are
  recorded as automation by mapping them to a parameter and recording the take as usual.
- **The preview.** A small box in the lower right corner of the main window (View > Panels > Camera Preview, or its
  close button, `camera.preview`): the camera picture shown like a mirror with the landmarks of the hand on it, the
  state (NO HAND, HAND or PINCH), the target and its value while you pinch, and a tooltip with the frames per second
  and the milliseconds the models took.
- **Calibration.** If the knob turns too little, too much or the wrong way, calibrate: Settings > Camera >
  **Calibrate**, View > Panels > Calibrate Camera Twist or `camera.calibrate`. The camera and the preview turn on and
  the preview box says each step: pinch and hold your hand still (1.5 seconds), keep pinching and twist right as far as
  is comfortable and hold, then twist left and hold. The span between your two ends becomes **Twist for full range**,
  the shake of your still hand sets the dead zone (a twist smaller than it is ignored, so a still hand does not drift),
  and a right twist the camera reads as a left one turns on **Reverse twist direction**. Letting go in the middle
  starts again; the command again cancels; nothing changes if it does not finish within 30 seconds. While it runs a
  pinch turns no knob.
- **Settings.** The Camera tab: the camera (the list is asked for with Refresh, so opening the settings never
  touches a camera), which hand (either, left or right), the full turn, **Reverse twist direction**, **Twist
  calibration** (the dead zone and the Calibrate button), fine control, **Pinch detection** (how loose a pinch may be;
  it does not change the twist), the preview, and the gesture commands. They are saved with the other settings
  (`workflow.json`), except what **Use for this project only** keeps in the project.
- **Privacy.** Frames live in memory only: they are never written to disk, logged, sent anywhere, put in a project or
  kept after the camera stops, and a lit dot shows whenever the camera runs. See [Privacy](#privacy).

## Controllers

Settings > Controllers > Set Up Controller... learns a hardware controller from the messages it sends: move each knob
and fader, press each key, and skip what the controller lacks. The wizard asks for eight knobs, eight faders, the
master fader, Play, Stop, Record, Loop, Bank Left, Bank Right and, last, Page Down and Page Up. If the controller has a
MIDI output the wizard also asks whether its knobs, faders and keys show values back (LED rings, motors, lit keys).
The result is a profile, remembered by the controller's port name, and the controller works the next time it is
plugged in.

- **Knobs and pages.** The eight knobs drive eight parameters of the selected device (or of the device the surface is
  locked to), in the order of the device's panel, leaving out the bypass switch. Page 1 is parameters 1 to 8, page 2 is
  9 to 16, and so on as far as the device goes; after the last page it wraps to the first. Page Up shows the next page
  and Page Down the previous one. Both are optional in the wizard. The commands `controller.knob_page_next` and
  `controller.knob_page_prev` do the same and have no default key (give them one in Settings > Keyboard). The status
  line names the page when it changes ("Knobs: Filter 9-16"). The page goes back to 1 when another device is
  selected, unless the profile keeps a page for each device (see below). A controller with a motor or LED ring
  receives the values of the new page at once.
- **Pick up values.** When a knob or fader is not where its parameter is (you selected another device, changed the
  page or the bank, or moved the parameter with the mouse), moving it does nothing until it comes within 2 percent of
  the value or sweeps through it, and then it takes over, so the sound never jumps. While a control waits, the status
  line says which way to turn it ("Turn knob 3 up to pick up Cutoff"). It is the same rule as MIDI learn. A relative
  encoder has nothing to catch, a parameter that steps through choices is set at once, and a fader that receives its
  value as feedback (a motorised fader) is already in place, so none of them wait.
- **The two options.** Pick up values (on for a new profile) and Keep the knob page for each device (off for a new
  profile, on remembers the page of every device for the session) are check boxes on the last page of the wizard and
  chips in Settings > Controllers while the surface runs a profile. They are saved in the profile file; a profile from
  an earlier version reads as the defaults.
- **Factory knob pages.** A device type that has a factory mapping (the Poly Synth, Compressor, Reverb, Echo,
  Stereo Delay and Distortion) puts the parameters that matter most on the first pages of the knobs: on the Poly
  Synth the first page is cutoff, resonance, filter envelope amount, oscillator mix, amp attack and release, chorus
  mix and master level. The other parameters follow in the device's own order, so nothing becomes unreachable. A
  device type with no factory mapping keeps its own order.
- **Touch-sensitive faders.** A profile can name a touch sensor for a fader (`fader_touch` with the fader's index,
  or `master_touch`), a note or a controller that is on while a finger is on the fader. The touch starts and ends
  an automation touch and one undo step, the same as on the eight-fader and OSC surfaces. The set-up wizard does not
  learn touch sensors; add the entries to the profile file.

## MIDI routing, machine control and computer keys

- **Routing table.** In Settings > Audio, under the MIDI inputs, **Add a route for** a keyboard input adds a row:
  the notes of that input on one channel (or any channel) play the rack device of that name, whatever is armed or
  selected. Click the device to step through the devices of the rack, click **change the channel** to step through
  any channel and 1 to 16, click **remove this route** to drop the row. Two keyboards can play two devices at once,
  and the same key on two channels plays two notes. A channel with no row plays the selected device as before. A
  row names its device, so it follows that device in whichever project is open; a name no device has leaves the row
  idle. The table is part of the app settings, not of the project.
- **Machine control device number.** An input set to **mappings only** answers machine control commands (play, stop,
  record, locate). Its **MMC device** chip (Settings > Audio) steps through every device (127, the default) and
  the numbers 0 to 7: with a number set, only commands addressed to that number or to every device are obeyed, so
  two boxes on two ports do not both move the transport.
- **Computer keys in MIDI Learn.** Arm a control with MIDI Learn and press a key (or a chord such as Ctrl+Shift+F6)
  instead of moving a controller: the key becomes the source of the mapping, shown as "Computer key Ctrl+Shift+F6" in the
  MIDI Mappings list with the port "Computer keys". A key works as a pad does: a toggle, a momentary button or a
  step. A key that is a shortcut of the program keeps its shortcut and cannot be learned; a learned key does
  nothing while a text field has the keyboard. A mapping on the focused device acts on whichever device is
  focused; a mapping on a given device acts on that device whatever is focused. The key is saved in the project like
  any other mapping.
- **Tempo from a surface.** A knob or fader mapped to the tempo, and the taps of Tap Tempo, change the tempo as one
  undo step for the whole gesture.

## Ducking

To make one track duck under another (a bass under a kick, a pad under a vocal), right-click the track's header and
choose **Duck from**, then the track to listen to. The same submenu is in the right-click menu of the track's device
in the rack and in the strip menu of the mixer (Duck from...), and in Track > Quick Sidechain.

- **What it does.** A Compressor named "Duck from Kick" is added at the end of the ducked track's insert effects.
  Its key (the sidechain input) is the Kick's output after its fader, so the bass dips as the kick is mixed. It is set
  to a 4:1 ratio, 5 ms attack, 120 ms release and a -24 dB threshold. The toast says which knob to turn: Threshold on
  the Compressor. A lower threshold ducks deeper, and a longer release lets the bass come back later. One undo takes
  the compressor and the key cable away.
- **Pre-fader.** Duck from (pre-fader) takes the key before the source's fader and pan (its parallel output), so the
  ducking does not change when you turn the source down. A muted source gives no key either way.
- **The list.** The other tracks are listed by name, each with its colour; folders are flattened. A track that is
  already a source is marked "(ducking)". With more than thirty tracks the list stops there and More... opens a
  pop-up with all of them.
- **Again.** Ducking from a track the track already ducks from adds nothing: the compressor is selected in the rack and
  the toast says "Already ducking from Kick". Ducking from several tracks adds one compressor for each.
- **Loops.** A track cannot duck from one it feeds, such as a bus it plays into: the key would loop back. The status
  line says so and nothing changes.
- **Remove Ducking.** Takes off every compressor made this way (they are found by their name and their key cable, so
  renaming a track does not break it) and the key cables, in one step. Renaming the compressor so it no longer starts
  with "Duck from" makes it an ordinary insert that Remove Ducking leaves alone.
- **Gentle Pump.** A different, shallower way to make a track breathe: a Sidechain Tool in pump mode on quarter notes,
  with no key and no other track. It follows the song position and tempo.

## Start screen and genre templates

The start screen (File > Start Screen, and at start-up) lists New, Open, the templates and the recent songs. The first
six templates ship with the program: **Ambient**, **Hip-Hop Boom Bap**, **House**, **Lo-fi**, **Synthwave** and
**Techno**. Point at one to see its card (a small picture of the song, then tempo, meter and tracks), click it to
start a new song from it. File > New from Template lists the same templates, with your own after them (at most sixteen
in all). A template opens as an untitled song, so Save asks for a place and the template itself is never changed.

Two short tours start from the box (one Guided tours card with a First Song Tour and a First Beat Tour button) and from the
Help menu. **Make your first song** (Help > First Song Tour) walks
through an instrument, notes, a loop, drums, a mix, saving and exporting. **Make your first beat** (Help > First Beat
Tour) is for beatmakers: add a drum machine, program a pattern of at least four hits, set the tempo, add a bass with
a clip of four notes, add chords (a clip with a three-note chord, or a Chord Wheel from Create > Create Player), loop
the clips and export. Each tour opens a new song and a small panel that outlines the control a step is about and goes
on by itself when you have done the step; Back, Skip and Close are always there, and the panel never takes the
keyboard. Once a tour is closed or finished the box stops offering the cards by itself; the check box at the foot of
the box, Show the tour cards, brings them back, and Help starts either tour at any time.

The picture on a template card and on each example card is the song seen from far away: one row per track, with a
block for every clip in the track's colour (the colour of the clip or its lane when it has one). It is made from the
song's file in the background, so the box never waits for it: a quiet placeholder shows until it is ready, and a card
whose file cannot be read has no picture. Pictures are kept in the `cards` folder beside the video proxies in the
per-user cache folder, one small file for each project file, named by a hash of the file's content: a file that did
not change finds its picture ready, a file that changed gets a new one, and the oldest are removed past two hundred.
The folder can be deleted at any time; the pictures are made again.

- **What is in one.** A tempo and a song key, eight sections on an 8-bar grid over 64 bars (Intro, Verse or Build,
  Chorus or Drop, Break, Outro), shown as ranges in the arrangement. Six named, coloured tracks: a kick and the rest of
  the drums (the drum machine with the pads of a factory kit), a bass, chords or a pad, a lead or arpeggio and a
  texture. Their clips are the factory clips, or short patterns derived from them, laid out so the song plays from the
  first bar to the last, with some sections left bare for your own parts.
- **The launcher.** Four or five scenes hold the main loops (intro, groove, hook, break), so the launcher is full
  the first time you open it with F10.
- **The mix.** Each track sits near -18 dBFS RMS (the channel's input gain sets the level, the faders stay near
  unity). The bass has the strip EQ on and ducks from the kick (Duck from, see Ducking). Two sends feed a space reverb
  and an echo. The master has a glue compressor and a limiter with a -1 dBTP ceiling, set so the song lands near
  -14 LUFS.
- **The song information.** File > Song Information holds the title, the author (Atomik Rack factory) and a note on
  how the template is built and what to try.
- **No audio.** A template uses only the program's own devices, so it is small and plays on any machine.

## Songs from another DAW

File > Import > Import Song from Another DAW opens a song made in another program and adds its arrangement to the song
that is open. It reads songs saved by Reason 12, 13 and 14 (`.reason`, self-contained or not: the audio the song holds
comes along) and DAWproject files (`.dawproject`), the open exchange format that Bitwig Studio, Studio One and Cubase
(14 and later) export (each program has a DAWproject export; the name of the menu item varies); the dialog, the choices and the import are the same
for both.

The song is read first, without changing anything, and the import dialog lists every track that has clips:

- **The box** brings the track in or leaves it out.
- **In the song** is what the track plays there: a mixer channel for an audio track, a device or a plugin for the
  others.
- **Plays in Atomik** is what it gets here. An audio track plays the song's own recordings. A track that plays notes
  gets the same plugin when it is installed (a VST3 by its id, with the sound the song saved for it; another plugin by
  its name, with its default sound), otherwise the closest built-in instrument; the arrows step through the plugin
  and the built-in instruments.
- **Use the song's tempo, meter and loop** replaces this song's tempo map, time signatures and loop with the
  imported song's. Leave it off to keep your own.

Import adds the checked tracks in one undo step: note clips with their notes, audio clips on the same part of their
recordings (stored in the project like imported audio), tempo ramps and steps, time signature changes and the loop.
The note under the list and the status line say what does not come along: device sounds and patches (other than a
VST3's), mixer settings, effects, automation other than tempo and meter, blocks, and plugins that are not installed.
A DAWproject song plays its audio at the speed it was recorded: audio that the other program stretched to the song's
tempo plays unstretched here, and the note counts those clips. Audio files that a DAWproject names outside the file are
looked up next to it (relative paths) or where the file says; one that cannot be found is listed and its clips are left
out.

## Share a project

File > Share Project (in the Project Files submenu, next to Export Project Archive) sends a song to a friend or a
collaborator as one file that opens anywhere. The panel has the **Title**, the **Author** and a **Note** (they are the
song information: SHARE writes them into it, as one undo step, when you changed them) and three check boxes:

- **Include a preview.** A listening copy of the whole song at -14 LUFS, made through the same path as Export Song as
  Audio File: an MP3 when FFmpeg is set up (Settings > Video), a 16-bit WAV file when it is not. The line after the box
  says which.
- **Include stems.** One 24-bit WAV file per mixer strip, from the stems export. It makes the share a good deal bigger.
- **Include plugin list.** The plugins the song uses, with their vendor and format, in the credits.

The line under the boxes says what the share will weigh ("This share will be about 12.3 MB"); it turns to the warning
colour above 500 MB, and the message when the share starts says the size first. SHARE asks for a file name
(`<title>.atomikz`) and writes the file on a worker, with progress in the status line and **File > Project Files >
Cancel Project Archive** to stop it; a cancel or a failure leaves no file behind. Export Project Archive and the
unpacking of an archive show the same progress, as a percentage after what runs ("Writing Night Drive.atomikz 42%"),
and stop with the same command.

The file is a project archive (the same stored ZIP as Export Project Archive, so any ZIP tool opens it) with more in
it: the project and every audio file it uses (taken from the project's folder, so the receiver needs neither your audio
folder nor your version of the factory library), `credits.txt` (title, author, note, the date, the version of the
program and the plugins with vendor and format, so the receiver knows what is missing), `preview.mp3` or
`preview.wav`, and the `stems` folder when asked for.

**Opening a share.** File > Open (or a drop on the window) takes an `.atomikz` file: a folder dialog asks where to
unpack it, starting in `Shared` beside the library folder (by default `Documents/Atomik Rack/Shared`), the project goes
into a folder of its own name there (`Name 2` when that exists; nothing that exists is touched), opens after the
question about unsaved changes, and the Song Information panel shows the title, author and note the sender wrote.
`credits.txt` is in the folder. A plugin the song needs that you do not have is listed the way a missing plugin
always is, and the song plays with a stand-in for it. A damaged archive, one with entries that leave its folder or
that no share holds, or one over the size limits, is refused before anything is written.

## Backup copies

Besides the project file, its versions and the autosave snapshots, Atomik Rack can keep a backup copy of every saved
project in a second folder, for example on another drive or in a folder you sync somewhere else. It is for the day a
disk fails. Settings > Backup has three controls: the **Backup folder** (None until you choose one, with **Choose...**
and **None**), **Keep** (how many copies of each project stay, 1 to 50, 10 by default; Shift moves it by ten) and
**Include audio** (on by default).

Every successful save, File > Save, Save As, Collect Files and Move Project alike, then copies the project into
`<backup folder>/<project name>/<project name> <date and time>.atomik` (the time is UTC, to the second, like
`Song 2026-11-10 093112.atomik`). With Include audio the audio files the project uses go into
`<backup folder>/<project name>/Audio/`. Audio is named by its content, so a file is copied once and later saves find it
there. The copy runs on its own worker after the save is done: it never delays a save and never fails one. Autosave
snapshots are for crash recovery and make no backup.

When there are more than **Keep** copies the oldest are removed. An audio file goes only when no copy that stays names
it: every project file in the project's backup folder is read first, and if one cannot be read no audio is removed at
all. Files you put there yourself that are not copies of this project are never touched. Two projects with the same
name share one folder in the backup folder, so give them different names.

If a copy fails (the folder is gone, the disk is full) the status line says `Backup failed: <the reason>` once per
session and every later failure goes to the log only; the save itself is fine and the next save tries again.

**File > Restore from Backup...** lists the copies of the open project, newest first, with the date and the size of
each. Choose one (Up and Down, a click, then RESTORE or Enter; a double click restores at once) and it opens as a new
unsaved song, like a template: it is never the song's file, so neither the copy nor the project is overwritten, and
Save asks where to keep it. The question about unsaved changes comes first. Its audio comes from the copy's own
`Audio` folder (a copy made without Include audio opens with its audio listed as missing, to be relinked).

## Themes

Atomik Rack has three themes: **Dark** (the one it always had), **Light**, and **Synthwave**, a neon night with a deep
indigo background, hot magenta and electric cyan accents, a magenta grid in the arrangement and meters that run cyan,
magenta and orange. **Settings > Themes** lists them with a row of sample colours each; a click on one uses it at once,
in every window and panel, and it is kept for the next start. View > Theme has the same choices (Dark, Light, Same as
System) and **Next Theme**, which steps through the whole list, and **Theme Manager...** opens the tab. The Theme row of
Settings > Interface shows the theme in use; stepping it goes back to Dark, Light and Same as System.

Your own themes are files. Below the list:

- **Duplicate** makes your own copy of any theme, named "<name> copy". Dark, Light and Synthwave cannot be changed or
  deleted, so a copy is how you start.
- **Rename** types a new name in the row (Enter keeps it, Esc leaves the old one). Two themes cannot share a name.
- **Delete** asks first. If the theme was in use, the choice goes back to Dark, Light or Same as System.
- **Edit...** opens the theme editor on one of your themes.
- **Import...** takes a theme file (`.json`), checks it, and copies it into the themes folder (with a number after the
  name if the name is taken). **Export...** saves the selected theme as a `.json` file you can share.
- **Open Themes Folder** shows the folder in the file manager: the `themes` folder next to `settings.json`. A theme
  is one `.json` file there, and you can edit it with any text editor (docs/EXTENDING.md, "Making a theme", has the format).

A file that is not a theme (it is not JSON, it has a colour that is not `#rrggbb`, or it is a newer version of the
format) is skipped when the program starts, with one message that lists the files and one line in the log; the file is
never touched. A theme that leaves a colour out takes it from the built-in theme it is based on, Light or Dark.

### The theme editor

The editor lists every colour of the theme in groups (Backgrounds, Text, Accents, Meters, Arrangement, Rack and
Mixer). Each row has a swatch and the colour as text:

- Click the **swatch** to open the colour picker; **Apply** gives the colour to that row.
- Click the **hex text** and type a colour, `#rrggbb` or `#rrggbbaa` when the colour is see-through. The row changes as
  soon as the text is a colour.
- **RESET** (shown on a row that differs from the theme it is based on) sets the colour back to the base theme's.
- **UNDO**, or Ctrl+Z (Cmd+Z on macOS), takes back the last change; the history lasts until the editor closes.
- Up and Down move to the next row, **SAVE** (Ctrl+S) writes the file, and **CLOSE** (Esc) writes it too when
  something changed.

Every change shows at once in the whole program behind the editor, including the part of the theme in use. When the
editor closes the program goes back to the theme in use. The colour tokens:

| Group | Tokens |
| --- | --- |
| Backgrounds | `background`, `rail`, `rail_hole`, `ear`, `panel_top`, `panel_bottom`, `back_top`, `back_bottom`, `plate`, `lcd`, `button`, `browser_bg`, `browser_row`, `tooltip_bg`, `error_bg`, `bevel_light`, `bevel_dark`, `section_line`, `ink`, `veil`, `dim` |
| Text | `text`, `text_muted`, `on_accent`, `on_dark`, `on_error` |
| Accents | `highlight`, `focus`, `selection`, `warning`, `mute` |
| Meters | `meter_low`, `meter_mid`, `meter_high` |
| Arrangement | `lane`, `lane_alt`, `lane_auto`, `grid_bar`, `grid_beat`, `grid_sub`, `row_black`, `key_white`, `key_black` |
| Rack | `screw_light`, `screw_dark`, `knob_top`, `knob_bottom`, `knob_track`, `knob_pointer`, `jack_light`, `jack_dark`, `jack_hole`, `led_off`, `cable_audio`, `cable_cv`, `cable_notes`, `cable_insert`, `cable_send`, `cable_sidechain`, `cable_shadow` |
| Mixer | `io_connected`, `io_free`, `io_unavailable`, `clip` |

Besides the colours a theme file can set `dark` (light type on dark surfaces), `accent_saturation` and
`accent_lightness` (the colours the devices and tracks get when nothing names theirs; Synthwave's are neon),
`corner` (the panel corner radius) and `glow`.

**Glow** is a soft halo behind the level meters (the mixer channels, the track meters of the arrangement, the
recording input meter of the transport bar, the big meter and the level bars of the effect panels) and behind the
playhead line (the arrangement, the piano roll and the tab editor). The last rows of the theme editor, under Glow,
turn it on and off (ON / OFF), choose its colour (ACCENT, the default, glows in the colour of what glows: the zone a
meter has reached, the playhead's own colour; or click the swatch to pick one colour for all of it), and set its
strength and its reach with two sliders. Synthwave glows; Dark and Light do not, and a theme file that has no `glow`
section does not glow either. In **Low power** (Settings > Interface > Performance) the glow is not drawn at all. Keep the text readable: the built-in themes keep their body text at a contrast
of at least 4.5 to 1 against every panel, and a theme you make is not checked.

The theme in use is a preference, not part of a project: songs look the same in every theme, and nothing about the
theme is saved in them.

## Sample rates and audio channels

- **Project rate.** A project runs at 44.1, 48, 88.2, 96 or 192 kHz. File > New at Sample Rate starts a project at one
  of them, and File > Convert Sample Rate moves the open project to another (every audio file the project uses is
  resampled into the project's folder, the originals stay, and the change is one undo step). Every device, the
  engine, the bounces and the exports work at all five rates; a bounce at 192 kHz is exactly as repeatable as one at 48
  kHz. Audio that is already at the project's rate is used as it is, so a project at 192 kHz holds four times the
  samples of one at 48 kHz: the memory limits are counted in samples and bytes, not in seconds, and a long project at a
  high rate may be refused on a machine with little memory. The audio device
  has to offer the project's rate to play it: when it does not, the audio does not start and its message lists the
  rates the device supports (a project can still be bounced and exported at any of the five).
- **Export rates.** The Export panel's SAMPLE RATE row offers PROJECT, 44.1, 48, 88.2, 96 and 192 kHz. MP3 and Opus
  files stop at 48 kHz and AAC at 96 kHz: the file is written at the highest rate its format holds.
- **Switching channels off.** On the Audio I/O panel at the top of the rack, click a channel's cell (the lamp and meter
  above its number) to switch that input or output off; it turns grey, and clicking it again switches it on. A
  switched-off input reads silence and a switched-off output sends silence, whatever is cabled to it, and when the
  highest channels are off the audio device is opened with fewer channels (no input is opened at all when every input
  is off). The choice is saved in the project and is one undo step. A bounce or an export ignores it: it renders what
  the project makes, not what the interface plays. A project with a channel switched off, or one at 88.2 or 192 kHz,
  is project format 50 and cannot be opened by an older version, which says which version it needs; every other
  project still opens in a version 49.
  A switched-off output is shown the same way elsewhere: its jack on the back of the Audio I/O panel is dimmed and says
  "off", and a mixer strip that plays into an Audio I/O pair with an off channel greys its output selector and writes
  "off" in it. In the selector's menu a pair with both channels off is greyed and cannot be chosen (its row reads "off: silent",
  and pointing at it says why); a pair with one channel off can still be chosen and reads "half off". A strip that
  already plays into a pair that went off keeps it, shown greyed with a warning dot.

## CPU use

The program times every device in the rack on the audio thread all the time; the cost is small (about half a percent
of a 64-frame callback for a hundred devices) and it never changes the sound. What it shows is the share of the
audio time a device uses: 100 % means the device alone takes as long as the audio it makes.

- **On the devices.** View > Show Device CPU (off at the start, then kept for the next start) puts a small figure on
  the name plate of every device in the rack, such as `3.2%` (one decimal below 10 %, whole percent above), averaged
  over about a second. A container shows the sum of the devices inside it. A figure above 25 % turns the warning
  colour of the theme.
- **On the mixer.** With the same switch on, each channel strip shows the total of its track in the top right corner of
  the name plate: the instrument, the channel and its insert effects.
- **The status line.** Rest the pointer on the status line at the foot of the window: the tooltip gives the engine load
  and its peak, then the five heaviest devices with the track each one belongs to and its own peak (held for two
  seconds). A plugin in its own process counts the time the program waits for it.
- **The hint.** When the engine load stays above 70 % for five seconds while the song plays, a card above the status
  line says which track uses the most CPU, such as "Track Bass uses the most CPU (41%). Freeze it?". Freeze runs Freeze
  Track on it (Unfreeze undoes it); Not now closes the card. Each track is suggested at most once per song, and a frozen
  track or one without clips is never suggested.

## Plugins

Options > Plugin Manager is the place to find, organise and fix the third-party plugins (VST3 and CLAP). Turning
plugins on, the scan folders and the sandbox stay in Audio > Plugins.

- **The table.** One row for every plugin the scan found: name, vendor, format, category (what the plugin says it is:
  instrument, effect or note effect), status, file and the time of its last scan. A file that failed to scan is a row
  too, with its reason in the status. Click a column head to sort, again to reverse. The star column sorts the
  favourites first.
- **Search and filters.** The search field finds a word in the name, vendor, path or a tag. The four buttons beside it
  step through their choices on each click: format (all, VST3, CLAP), status (all, OK, failed, unsupported,
  quarantined, disabled), category and tag.
- **Choosing rows.** A click chooses a row, Ctrl (Cmd on macOS) toggles one, Shift chooses a range and Ctrl+A all the
  rows shown. The buttons act on the chosen rows.
- **Favourites.** Click the star of a row, or press Space on it. In the device browser the starred plugins come first,
  in a Favourites group and at the top of their kind.
- **Tags.** Type a tag in the Tag field and press Add Tag (or Enter): the chosen plugins get it. The tags of the first
  chosen plugin are listed beside the field; click one to take it off. In the device browser type `#` and the start
  of a tag in the search field to list the plugins that have it. Tags are the same words as in the file browser.
- **Disable.** Hides the chosen plugins from the browser and the menus. A project that uses a disabled plugin still
  loads it, and Enable shows the plugin again.
- **Quarantine.** A plugin whose process ends, or that cannot be loaded, three times in a row is quarantined: it is
  hidden like a disabled one and a message says so once. A process that the application stopped because it
  answered nothing for seconds is not a crash and does not count. An instance that ends without a fault, or a load that works,
  starts the count again. Try Again takes the chosen plugins out of quarantine (and scans failed files again).
- **Learn in the plugin window.** Each plugin editor window has a thin strip docked to its top edge (below it when the
  window is at the top of the screen): the plugin's name, LEARN AUTOMATION, LEARN MIDI, what happened last and a close
  button. Pick a mode, then move any control in the plugin's own interface. LEARN AUTOMATION shows that parameter's
  automation lane in the arrangement, adding an empty lane when it has none; LEARN MIDI waits for a hardware control
  and maps it to that parameter (the strip says which: `Cutoff ← CC 21 ch 1`). The mode stays on for the next
  control; click the lit button or the close button, press Esc in the main window, close the editor or turn on MIDI
  Learn to stop. The plugin device's right-click menu and the command palette have Learn Automation from Plugin Window
  and Learn MIDI from Plugin Window. Where the strip cannot be shown (a Wayland session), the parameter pane (PARAMS)
  has the same two buttons, and a touch on one of its rows works the same way.
  A plugin that offers presets (CLAP presets, preset files, the program lists of a VST3 plugin) also gets `<`, the name
  of the preset loaded last and `>` on the strip: the arrows load the previous and the next preset, and a click on the
  name opens the list as a small pop-up under the strip: a search box (type to narrow the list) and the presets, with
  the one loaded last highlighted. Click a preset, or use Up, Down and Enter, to load it as one undo step; Esc or a click
  outside closes the pop-up. Where the system cannot show the pop-up window, the list comes up in the PARAMS pane
  instead. A BYPASS button after the Learn buttons leaves the plugin out of the signal path and switches it back in
  (one undo step; lit while bypassed). On a narrow strip the preset name goes first, then the arrows, then BYPASS, so the
  status text stays readable.
- **A/B compare on every device.** A device can hold two complete settings, A and B, and switch between them to compare
  two sounds. Select a device and choose **Compare Device A/B** (right-click menu or command palette; no default key):
  the first switch starts the comparison with B as a copy of A, and each switch after it puts the other settings in
  place as one undo step (Undo goes back across a switch and the letter follows). **Copy A to B** (it reads Copy B to A
  while B is live) puts the live settings into the other slot without touching the device. A plugin window has an `A|B`
  toggle on its strip (left of the preset arrows; on a narrow strip it goes right after the preset name), and the name
  plate of a built-in device shows a small `A` or `B` chip while it is being compared: a click switches. The settings
  of a plugin are read from the plugin first; one that cannot hand its state over (too large, not answering) refuses
  with a message and nothing changes. The two slots live in the session only: a saved song holds the live settings,
  exactly as before, and the other slot is dropped when the device is deleted or replaced and when a song is opened or
  started new. This is not the Blind A/B Test (a listening test of an effect against its bypass) nor the Mixer's
  Compare A/B of whole mixes.
- **VST3 programs.** A VST3 plugin whose units offer program lists shows those programs in its preset menu, grouped by
  list, before its `.vstpreset` files. Choosing one sets the unit's program-change parameter, as a change in the
  plugin's own editor would.
- **Early cables.** With Mixer > Align Returns off, an audio cable that reaches a device earlier than another cable into
  the same device (a sidechain key from a latent source, say) gets an amber dot on the back of the rack. Hover the cable
  for the delay in frames and milliseconds; switching Align Returns on lines the cables up and the dot goes.
- **Rescan.** Rescan All scans every plugin folder again, Rescan Selected only the files of the chosen rows. The scan
  runs in the background: the panel shows how far it is and the same button becomes Cancel.
- **Show in Folder.** Opens the file manager at the file of the first chosen row.
- **Where it is kept.** Favourites, tags, disabled plugins and the quarantine are saved by the plugin's own id in
  `plugins_user.json` beside the settings file, so they stay with a plugin that moved to another folder. A missing or
  damaged file reads as empty.

## ARA plugins

ARA (Audio Random Access) is a way for a plugin to work on the audio of your clips: it reads the clip's audio, keeps
its own edit of it and gives back the edited sound. Atomik supports it for VST3 and CLAP plugins, which run in the
sandbox like any other plugin. A plugin that has an ARA side reads `VST3 ARA` or `CLAP ARA` in the device browser and in
the Plugin Manager.

- **Edit a clip.** Select one or more audio clips, then choose Audio > Edit with ARA Plugin and the plugin
  (the same list is in the right-click menu of a clip). Clips that play one file share one edit, each as a region of
  it. The plugin's editor opens with the clips selected: what you select in the arrangement is what the plugin sees
  as its selection. The audio must be at the project's sample rate, a clip with pitch edits cannot be edited, and one
  clip belongs to one ARA plugin; the message says which is the case.
- **The sound.** The plugin's sound is rendered ahead of time and the clip plays that render instead of its file. Gain,
  fades, the envelope, crossfades, reverse, looping and warp apply to it after, as to any file, and the waveform shows
  what is played. While a render is being made the clip shows CALC and plays the render so far. A bounce, Bounce in
  Place, Freeze, Separate Stems, Export and the clip launcher all hear the edit, with no plugin needed.
- **Saved in the project.** The renders are kept in the project as ordinary audio, and the plugin's own data beside
  them, so the project plays and bounces without the plugin. A plugin that is not installed shows MISSING and the
  clips play their saved renders. A save waits for the renders that are still being made, in the background: a notice
  shows how far they are, and SAVE NOW saves with the renders as they are (the ones not done are saved as out of date
  and are made again when the project opens). Export Project Archive, Share and Save as Template carry the plugin's
  data and the renders along; the editor reopens with the zoom and scroll it had.
- **What the chips say.** An audio clip edited by an ARA plugin carries a small ARA marker. OUT OF DATE means the clip
  plays an earlier render; MISSING that the plugin is not installed or is turned off; FAILED that it could not follow
  the song; CRASHED that its process ended (the clips play their last renders, and a few seconds later the plugin is
  reloaded once by itself from its last saved edits; a second crash within five minutes waits for you); NOT RESPONDING
  that it is alive and does not answer. Point at a chip for the plugin's name and the reason it gave.
- **More commands.** Open ARA Editor opens the editor of the selected clip's edit. Detach ARA Edit (Keep the Sound)
  turns the clips into plain clips on the sound the plugin made; Detach ARA Edit (Restore the Original) makes them
  play their own file again. Make ARA Edit Unique gives clips that share an edit an edit each. Reload ARA Plugin starts
  a plugin again after it failed or crashed. Each is one undo step; the last four are in the same menus.
- **The transport.** A plugin can ask to start, stop and move the playhead and to set the loop. Audio > Plugins has the
  switch ARA plugins may control the transport (on by default).

## Windows

The rack and the mixer can leave the main window (View > Panels > Detach Rack and Detach Mixer, or by closing their
window to put them back). The main menu bar is at the top of each of those windows, the same bar as in the main window:
the same menus, the same check marks and the same dimmed items, so a command is always one click away from the window
you work in.

- **Which pane a command acts on.** A command that works on "the pane with the keys" works on the pane of the window
  whose bar you used. Edit > Select All, Copy, Cut, Paste, Duplicate and Delete act on the rack devices in the rack
  window and on the mixer strips in the mixer window. Keyboard shortcuts work in every window as before.
- **One open menu.** Only one menu is open at a time. Opening a menu in one window closes the one open in another, and
  a menu closes when its window loses the focus. While a menu is open the arrow keys, Home, End, Enter and Escape work
  it, in whichever window it is; there are no Alt or letter shortcuts for the menu titles.
- **Size.** A window with the bar is never narrower than the bar. The window's size and place are saved as before.
- **Recording Meter.** View > Recording Meter opens a small window of its own with a large input meter for every armed
  audio track: a left and a right bar (one for a mono input), the held peak in dB and a clip lamp that stays lit until
  you click the row. It reads the same input, after the input gain, as the meter in the track's header. With no track
  armed it says so. The window's place and size are remembered.
- **Big Meter.** View > Big Meter shows a large two-channel meter over the rack, and View > Detach Big Meter moves it
  into a window of its own. Its arrows step through the pairs of Audio I/O channels, VU, PPM and PEAK choose the
  ballistics, and its buttons set the hold marker and the VU reference. Point at any of its controls for a tooltip, or
  turn on Help Mode for the longer explanation, in its window too.
- **Kept for the next start.** View > Show Device CPU, View > Big Meter and the Big Meter's choices (the pair, VU, PPM
  or PEAK, the hold marker and the VU reference) are kept in the interface state, so they are as you left them. The
  pair is kept by the name of its first channel (Out 3-4 stays Out 3-4): an interface that has no such pair shows the
  first output pair instead, and the choice comes back when the interface does.
- **No bar.** The small windows (Spectrum EQ, Piano Keys, Video, Recording Meter) and the detached browser have no menu bar. On macOS the
  menu bar is the system's, at the top of the screen, and the windows draw none.

## The assistant

The assistant is off until you set it up, and while it is off nothing runs, nothing is sent and no network client exists.
Its page is **Settings > Assistant** (the last of the pages in the sidebar).

- **Off and On.** The switch at the top. Turning it on needs a provider; when you press Apply the first time, the
  program asks the question below before it sends anything.
- **Providers.** Add one of Anthropic (Claude), OpenAI, Ollama, LM Studio, a llama.cpp server or a custom
  OpenAI-compatible address. The preset fills in the name and the address (editable for the servers on this computer and
  the custom one; plain `http` is accepted only for this computer, every other address must be `https`). None is chosen
  for you. **Use this provider** picks the one in use; **Remove provider** forgets it and its key.
- **The key.** Paste it in the key field and press Enter or **Save key**: it goes to the system's key store (Credential
  Manager on Windows, the Keychain on macOS) and the field then shows dots. It is write-only: **Replace** and
  **Remove** are the only things you can do with it later, and it is never saved in a setting, a project, a log or the
  clipboard. Where there is no key store (Linux, for now) keys are kept for the session only, and the page says so.
- **Model and Test connection.** **Test connection** asks the provider for its models and, for a server of the
  OpenAI family with a model chosen, finds out whether it calls tools. It runs in the background, fills the model list
  (click a model to choose it) and says what it found. For Claude the model starts as `claude-opus-5-5`; the picker
  also lists `claude-sonnet-5-5`. A test is a request like any other: it is in the send log, and it asks the question
  below first when you have not answered it yet.
- **Free and private.** Ollama or LM Studio with a model that supports tool calling runs on this computer at no cost and
  sends nothing away. The program names no model and downloads none.
- **Cost.** The page shows this run's and this month's totals (requests, tokens, dollars) and the price table, with a
  price you can set for any model. There is no limit: the cost is shown and never stops a request. A model without a
  price shows tokens only, and a server on this computer costs nothing.
- **What is sent.** **Anonymise names** sends tracks, devices and clips as Track 3, Synth 2; **Run while the song plays**
  (on by default) lets the assistant work during playback.
- **Chat history.** **Per project** keeps each project's conversation in the program's data folder (never in the project
  file); **Keep none** forgets it. **Clear History** deletes what is kept.
- **Send log.** How many days (30 by default) and how many megabytes (50) the log keeps; **Clear send log** empties it.

**The question before sending.** The first time the assistant would send to a provider, and whenever the address of
that provider moves to another host, a box says who gets the requests and where, which model, what is sent by default
(your messages, a text summary of the song, the notes of the clips it asks for, numbers from its analyses), what is
never sent by default (audio, file paths, plug-in states, the author, e-mail and web address of the song, anything about
the computer), that the provider's own terms and data retention apply, where the key is kept and how the cost is shown.
**Yes, I agree** is kept for that provider and host (and can be taken back in Settings > Assistant); **No** leaves the
assistant off. Nothing is ever sent to a host that was not agreed to.

**Help > Assistant Send Log.** Every request, newest first: the time (UTC), who got it, the model, what it carried, how
much went each way, the tokens and the cost. Select a row to read the request exactly as it was sent, with the key
hidden. **Export...** writes the records to a file, **Clear** empties the log. Records older than the days set, or
beyond the size set, are dropped, oldest first.

**The Assistant pane.** Once the assistant is on, **View > Panels > Assistant** (`Ctrl+Shift+A`, `Cmd+Shift+A` on macOS)
shows its pane on the right of the window, left of the Undo History and Track Panel columns. **View > Panels > Detach
Assistant** puts it in a window of its own (closing that window docks it again), like the rack, the mixer and the
browser. While the assistant is off the pane and its commands do nothing; when it is on but no provider is set up or
agreed to, the pane says so and **Open Settings** goes to the page.

- **Talking to it.** Type in the box at the bottom and press Enter (Shift+Enter breaks the line) or **Send**. Each
  message is one request that you start: the assistant cannot start one by itself, one runs at a time per project, and at
  most six start in a minute. Its answer streams in as plain text; an address in a reply is only text and is never
  opened. A quiet line under it lists the tools it used (**Read the song · Drafted a proposal**), and each request shows
  what it cost, tokens and dollars (or **this computer** for a local server), with this run's and this month's totals
  under the box. Nothing is ever stopped because of cost.
- **Context chips.** Above the box, **Selection: 1 clip** and **Loop: bars 9-16** say what goes with your message
  besides the song summary: what you have selected and the loop range. The **x** of a chip leaves it out of the next
  message.
- **Include audio.** Left of Send, a check box that is off for every new message and never stays on: it goes back off
  after each send. Switched on, **Send** first renders the range on a background thread and shows, above the box, what
  will go (`Audio: master, bars 25-40, 3.1 MB`); nothing is sent until you press **Send** again, and **Cancel** (or
  Esc) puts your message back in the box. The range is the loop while the loop chip is on, else the time selected on
  the arrangement, else the song from the bar under the playhead, and never more than 30 seconds. It is the master, or
  the strips selected in the mixer while the selection chip is on. A provider that hears audio gets a 16 kHz mono WAV
  of that range; one that reads pictures only (Claude) gets a spectrogram picture of the same render (time left to
  right, frequency up on a logarithmic scale from 40 Hz to 16 kHz, brightness is level, about 30 KB). A provider that
  takes neither leaves the box disabled, and hovering it says why. A plug-in that is not installed plays as its
  stand-in. The audio goes with that one request only: it is not kept in the conversation, and the send log shows the
  kind, the range and the size (`audio 3.1 MB bars 25-40`), never the sound. No other message ever carries audio.
- **Asking how.** Ask how the program works ("what does Help Mode do?", "where is the loop?") and the assistant
  answers from this manual, the device reference and the help of each control, not from memory, and says where: the
  answer cites sections as **Manual: Help Mode**, shown as links under it. Click one and the built-in manual opens at
  that section. A section that does not exist is shown as plain text, never as a link. "What does this do?" works from
  where you are: the assistant knows the pane that had the keyboard, what you have selected and, in Help Mode, the
  control the pointer last explained. It answers in the language of the interface (English or French). While no
  provider is set up and agreed to yet the box becomes a manual search: type a question and the sections that match
  come back as the same links, with nothing sent anywhere.
- **Ask about what you click.** Right-click a clip, a track header, a device of the rack, a selection of clips, the
  notes of the piano roll, or an empty stretch of a lane (or a time range you selected) and the menu ends with **Ask
  Assistant**. Its submenu lists only what fits the thing you clicked, in the same words every time: **Make a variation**
  (a note clip or some notes: it lands as a take over the same range, so the original stays), **Fill this gap** (an
  empty range: a part that fits what is around it, placed inside that range only), **Tighten** (timing only: the notes
  stay the notes), **Darker** and **Brighter** (the tone, with the program's own devices on the track), **Explain this**
  (an answer from the manual, with its links, and nothing is proposed), and **Custom...**. **Custom...** opens a
  one-line box at the click with the target as a chip above the line (`clip c4`, `bars 9-16 on Bass`): Enter sends,
  Esc or a click outside closes it. The result appears next to where you asked, as a small card with the answer as it
  streams, or the proposal's title and summary with **Preview**, **Accept** and **Reject**, and **Open in pane**; the
  same request and the same card are in the Assistant pane, and the buttons do exactly what the pane's do. Closing the
  small card (the **x**) leaves the card in the pane, and the small card works while the pane is closed. **Edit > Ask
  Assistant about the Selection** (`Ctrl+Shift+L`, `Cmd+Shift+L` on macOS) opens the same box for what the focused pane
  has selected: the notes of the piano roll, the device of the rack, or the clips, time range or track of the
  arrangement. The entry is not in the menus while the assistant is off; while it is on but no provider is set up and
  agreed to yet, it opens Settings > Assistant (or the question before sending). An ask is a request like any message:
  it goes through the same question, limits and send log, and it drops the pane's selection and loop chips because the
  thing you clicked is the target.
- **Stop.** **Stop** (the Send button while a request runs) or Esc in the box ends the request at once; what the
  assistant had not finished is not kept. When a request ends for another reason the pane says so in plain words: the
  key was refused (check it in Settings > Assistant), too many requests (with the time to wait), no connection, the
  model declined, the answer was cut at its length limit (**Continue** asks it to go on), or a limit of the request
  was reached (30 tool calls, 8 analyses, 5 proposals, 5 minutes, settable).
- **Proposal cards.** When the assistant wants to change the song it drafts a proposal and a card appears in the
  conversation: a title, a summary, the **parts** with check boxes (a part that takes something away is red and listed
  first; unchecking a part unchecks what depends on it), **What changes** (the same lines as the comparison of two
  versions: `+` added, `-` removed, `~` changed) and chips for what it touches (click one to select it in the song).
  **Preview** tries the checked parts in the song without keeping them: the arrangement, the rack and the mixer show
  them and playback plays them; **End preview**, or any edit of yours, puts the song back, and the card stays.
  **Accept** puts the checked parts in the song as one undo step called **Assistant: the title**; the Edit menu says
  so (**Undo Assistant: Bassline for the drop**). **Reject** closes the card, which stays in the conversation and can be
  opened again. A card accepted in part stays open for the rest. If the song changed since the proposal was drafted
  and it still applies, the card says so and shows the fresh changes; if it no longer applies the card says why and
  **Ask again** sends the failure and a fresh summary to the assistant. Preview and Accept are off while recording
  (the card says why) and work while the song plays. Nothing the assistant says changes the song until you accept.
- **Basslines and melodies.** Ask for "a walking bass under the chords" or "a rising melody over bars 9-16" and the
  assistant makes it with the program's own generators and drafts a proposal that puts it on a new note lane named
  **AI: ...**. The bassline follows the song's chord lane, the chords read from a clip, or chords you name, in a pattern
  (root, root and fifth, octave, walking, syncopated, or following the kick of a drum clip), inside a range, at a density.
  Roots fall on the chord changes, no note crosses a change, and a walking line leads into the next chord by a semitone.
  The melody stays in the scale (the song's key, or one you name), follows a contour (rising, falling, arch, wave,
  static), repeats a motif of one to four bars with variation, prefers steps to leaps and answers a leap with a step
  back, puts the first beat of a bar on a chord tone as often as you ask, and ends each four-bar phrase on a stable
  degree, the last one on the tonic. The same seed always gives the same notes, so "another take" is a new seed, and a
  higher density only adds notes. Nothing reaches the song until you accept the card.
- **What it can generate.** For a part, the assistant uses generators instead of writing long lists of notes. It can
  write **drums** with the drum generator's own rules (four on the floor, broken beat, half time or straight, with
  density, variation, fills every few bars, accent and swing, on the kit keys you name), a **chord progression** in a
  key and mood with voice leading (the chord wheel's twelve moods, close, open or wide voicings, sevenths or ninths),
  and it gives the chord symbols too so it can also write them to the chord lane. It can write an **arpeggio** by
  playing the Arpeggiator over your chord lane, chord symbols or a clip's notes, offline, with the device's own order,
  rate, octaves, gate, swing, random seed and step pattern (rests, ties, accents). It can run a **note tool** (quantize,
  humanize, velocity shapes, transpose in scale, legato, random alteration) on a copy of a clip, and look up **theory**
  (the notes of a scale or a chord, roman numerals, chords that can follow a chord, the key of a clip). A generator
  only drafts notes, the same seed always gives the same notes, and the song does not change until you accept a
  proposal. Generated notes land on a new note lane of the track named **AI: the part**, so your own clips are not
  touched; a variation of a clip you have lands as a take over that clip, with your original in the take group under it;
  a part for a track that does not exist yet comes with a new built-in instrument.
- **Your library.** Ask for "a warm pad preset on a new track" or "add my Kick 01 pattern to the drum lane at bar 1" and
  the assistant looks in your library folder and in the factory content, the way the Library sections of the browser
  list them: device patches, containers, note clips and audio loops, with their names, tags, favourites and authors. It
  finds an item by words, a `#tag` or `fav`, and names it by an id it was given for this conversation, never by a
  file path (no path is ever sent). It can put a **patch of one built-in device** on a new instrument (with its own
  track) or a new effect (on a track's inserts, after another effect or on the master), or replace the sound of a
  device that is already in the song (that part of the proposal is marked as taking something away, and **Undo** brings
  the old sound back), and it can put a **note clip** on a note lane at a bar. It does what a double click or a drag
  from the browser does, so the same undo step holds it all. A patch for a plugin, a container, a patch of several
  devices and an audio loop are listed but not placed by the assistant: it tells you, and you load them from the
  library yourself. If an item was moved or deleted between the question and the answer, the assistant is told and
  lists the library again; a card whose item is gone before you accept goes stale.
- **Commands.** A proposal may run a few of the program's own commands on the things it names, never on what you have
  selected: join, reverse, split at a bar, mute or unmute clips and lanes, colour clips, lanes and tracks, and run a
  note tool over every note clip of a track. They are previewed, accepted and undone with the rest of the card; files,
  settings, windows, transport, recording, plug-ins and undo are never run by the assistant.
- **Routing and the mixer.** The assistant can route as well as write. Ask for "send the drums and the bass to a new
  reverb at -12 dB" and it puts a built-in effect on a free send return, sets the sends of the tracks to it, and can
  "sidechain the bass compressor from the kick" by cabling the kick track's channel to the compressor's sidechain input
  and switching the sidechain on (a Compressor, Gate, Dynamic EQ, Sidechain Tool or Space Reverb has one). It can make a group bus and play
  tracks into it, move a track to a bus or back to the master, and cable two sockets (or cut a cable) by device and
  socket name, with the checks of patching by hand: the kinds must match, an input takes one cable and a loop is
  refused, and a refusal comes back to it as a plain sentence so it can fix the proposal. Cutting a cable the song
  already had is marked **destructive** on the card and listed first; cutting a cable that the same proposal made is
  not. It reads the routing from the song summary (each track's channel, where it plays, the buses, the returns and the
  sidechains) and the ports of a device from its description. Everything lands as one undo step.
- **The arrangement.** The assistant can change the arrangement by bars. Ask for "an 8-bar intro made of the first 8
  bars of the verse, with 8 bars inserted before it" and it opens the bars, then copies the clips into them. It can copy
  or move the clips of a range of bars to another bar (for every track, or the tracks you name), duplicate a section
  after itself or to a bar, open empty bars (everything after them moves later, on every track, and so do markers,
  sections and tempo and meter changes) and delete bars (the gap closes). These are the edits you have by hand:
  **Insert Bars at Locators** and **Remove Bars at Locators** and copying a time selection, so a clip that crosses the start
  of a range is split there, a copy takes the part of a clip inside the range and leaves the original, and a frozen
  track refuses inserting and removing. A copy carries clips, automation clips included, but not the chord lane,
  markers, sections or tempo and meter changes; a duplicated section also copies its chords (into the free places of
  the chord lane) and gets its own section marker, named like the original followed by 2. A copy onto bars that already hold clips stacks on top of them. Deleting bars is marked
  **destructive** on the card and listed first. It reads the bars of each section from the SECTIONS line of the song
  summary. Everything lands as one undo step.
- **Build a beat from a sentence.** Describe the whole thing and the assistant plans it: it reads the song, then
  drafts **one card** with a part for each piece (tempo and key, a track for each instrument, the generated drums,
  chords, bass, arpeggio or melody, a bus or a reverb return with the sends to it, a sidechain, sections and a basic
  arrangement). Try "a 92 bpm boom-bap beat in A minor: drums, bass, chords and a reverb bus", or "a 16-bar house
  loop with an intro and a drop, a sidechained bass and an arp". What to expect: nothing changes in the song while it
  works; the card lists the parts in the order they are built, with a checkbox for each one. **Preview** plays the
  checked parts for real, **Accept** puts them in the song as one undo step, and you can uncheck what you do not want
  first: unchecking a track also unchecks what needs it (its clips, its sends, the bus it plays into), and checking a
  part again brings back what it needs. A bassline, melody or arpeggio that follows the chords uses the chords the card is about to write, so the parts agree before you accept; a requested length ("a 16-bar loop") sets the end of the song. A request is limited to 5 proposals, 200 steps and 4000 notes, so for a very
  big wish the assistant builds the core and tells you what it left out; ask again for the rest.
- **The assistant reads the mix.** Ask "how does my mix sound?", "is the bass fighting the kick?" or "what is wrong with
  the low end?" and the assistant measures the song with the program's own analyses, on a copy of it, and answers from
  the numbers: Check Mix (the level a compressor or amp is fed, the loudest peaks of the master and which tracks drive
  them, low end lost in mono, the low mids, a bass root or fundamental that is too weak), the Masking Map (which tracks
  cover each other, in which band and in which bars), the meters of the master (loudness, range, true peak, phase
  correlation, width, balance, the 31 third-octave bands and the tonal balance against the Balanced target), the kick
  and bass check, the energy of each section, the resonances in a track's sound, the chords and key of an audio clip,
  and the numbers of a bounce (nothing is written to disk). It never hears the song and changes nothing: what it says
  comes from these measurements, and it quotes them. Each problem it finds has a short id (**f1**, **f2**, ...) that it
  names in its answer, so you can follow what it means. A request runs at most 8 analyses and an analysis covers at
  most 64 bars (a longer range is cut and the result says so); the analyses run in the background, so the program stays
  responsive, and Stop ends them. A song with third-party plug-ins is analysed with their stand-ins (silent for an
  instrument, the dry sound for an effect), and the assistant says so.
- **Per-track numbers for the mix.** For questions like "why is my low end muddy?" the assistant reads each track's level, crest factor, stereo width, correlation, what a mono playback does to its low end and its bands against the master's, with the worst masking pairs and the bars where they happen, from the same render Check Mix does (at most about 3000 tokens of numbers; with many tracks the bands thin out first, then the quietest tracks are left out and it says so).
- **Fixing what the analyses found.** When Check Mix, the Masking Map or the kick and bass check lists a finding with a fix, the assistant can apply that fix in a proposal: the same steps as the fix button of the finding (a Gain Tool trim, a low-mid cut, mono, a Clipper on the master, a dynamic cut, a phase fix), on built-in devices only, and never removing anything. Each is one item, so you can accept the ones you want; if the song moved on since the analysis, the assistant is told and runs it again.
- **Numbers before and after.** After it drafts a proposal that changes how the song sounds, the assistant can measure it: it renders your song offline twice, over the bars it picks (up to three minutes of song), once as it is and once with the proposal applied on a copy, on a background worker, so nothing plays, the song is not touched and the program keeps responding. It reads the master's integrated loudness, true peak, loudness range, correlation, width and the 31 third-octave bands, the level, peak and bands of the tracks the proposal touches, and the masking score (0 to 1, as in the Masking Map) of the pairs of tracks it touches. The card then shows the main numbers under **Measured** (`master -9.8 -> -10.1 LUFS`, `level t2 -15.0 -> -21.0 dB`, `masking t2<-t1 0.71 -> 0.38`, where `t2<-t1` means track 1 covers track 2), and the assistant tells you what they say. The numbers go away when the proposal is revised or the song changes under it. Plugins that are not built in are replaced by stand-ins in both renders, so their sound is not in the numbers, and the assistant says so. A measurement counts as one of the request's analyses.
- **Ask about your mix.** Describe the problem in your own words: "my mix is muddy" or "make the drop louder without
  clipping". The assistant analyses the song with the fewest measurements that answer it, tells you in plain words what
  the numbers say, and drafts a card of moves on the program's own devices (a cut on the track that covers another, an EQ
  band, a compressor, the Stereo Tool, a Gain Tool and a Clipper on the master, a fader, a pan or a send), one item for
  each so you can uncheck what you do not want. It then measures its own card and reports the result: **Measured** on the
  card shows the masking score, the loudness or the true peak before and after, and its reply quotes the same numbers. It
  never says something got better that it did not measure. What to expect: nothing changes while it works; **Preview**
  lets you hear the card, **Accept** puts it in the song as one undo step, and the numbers are a guide, not a verdict:
  you decide by ear.
- **Claude Code and other MCP clients.** An MCP client you run on this computer, such as Claude Code, can work on the
  song you have open with the assistant's own tools: it reads the song, generates notes, runs the analyses and drafts
  proposals, and each proposal waits as a card in the Assistant pane for you to preview, accept or reject. It never
  changes the song itself. To connect it:
  1. In **Settings > Assistant**, tick **Let MCP clients work on the open song** under **MCP clients** and answer **Yes,
     I agree**. This works without a provider of the program's own; the Assistant pane then shows to hold the cards.
  2. Connect the client once. For Claude Code, run the command the settings show (**Copy command** puts it on the
     clipboard), for example on Windows:
     `claude mcp add atomik-rack -- "C:\Program Files\Atomik Rack\atomik-mcp-bridge.exe"`.
     Any other MCP client takes the same program in its configuration, for example in a `.mcp.json` file:
     `{"mcpServers": {"atomik-rack": {"command": "C:\\Program Files\\Atomik Rack\\atomik-mcp-bridge.exe"}}}`
     (on macOS the program is `Atomik Rack.app/Contents/MacOS/atomik-mcp-bridge`, on Linux `atomik-mcp-bridge` beside
     `atomik`).
  3. Ask Claude Code about your song. Each tool it uses shows as a quiet line in the pane; what it writes stays in Claude
     Code. A client can start before Atomik Rack does: until the program runs with the setting on, it has one tool,
     `atomik_status`, that says what to do.

  `atomik-mcp-bridge` talks to the program on this computer only (127.0.0.1), with a secret made anew at each start and
  kept in `live-mcp.json` next to `settings.json`, which only you can read. One client at a time; its calls count
  against the same limits as the pane's requests (at most six requests a minute), and while it works the pane waits.
  The client sends what it reads to its own AI provider, under that provider's terms; **Anonymise names** applies to it
  too. Untick the setting to close the connection at once.
- **History.** The conversation of a project is kept in the program's data folder, keyed by the project file (a song
  that was never saved keeps it for this run), or not at all with **Keep none**; **Clear** in the pane header and
  **Clear History** in the settings delete it. It is never in the project file.

## Privacy

Atomik Rack sends nothing about the user or the computer. Besides the one-time downloads of model files, which only the
user starts after a dialog (the hand models and the stem models, nothing is sent with them), its only network request besides the assistant (below) is
the optional check for a newer version (Help > Check for Updates, and once a day when the user said Yes to the question at the first start): one
HTTPS request to the project's page for the list of releases, carrying only the program name and version as the
User-Agent. Nothing is downloaded or installed, and until the question is answered nothing is sent. How it works is in
[ARCHITECTURE.md](ARCHITECTURE.md#the-update-check); the choice is in [DECISIONS.md](DECISIONS.md#s-the-update-check).

The assistant is off until you set up a provider (Claude, OpenAI, Ollama, LM Studio, a llama.cpp server, or any other
OpenAI-compatible address) and agree to what is sent to it; none is chosen for you and nothing is downloaded. Once it is
on, each request is one HTTPS request to the address you set up (plain `http` only to this computer), carrying your
message, a short text summary of the song and the notes or numbers the assistant asks for. It never carries audio unless
you switch that on for one request, nor file paths, plugin states, the author, e-mail or web address of the song info,
or anything about the computer. Your key is kept in the system's key store (or for this session only, where there is
none) and is never written to a project, a setting, a log or the clipboard. Every request is written to the send log,
with the key hidden, so you can read exactly what left the computer, and each request shows what it cost. What the
provider does with the request is governed by that provider's own terms. Nothing is queued or sent in the background.

Feedback is the same: the program sends none and uploads no crash report. Help > Send Feedback… and Report a Problem…
(and REPORT in the banner after a crash) only open the project's GitHub issue form in the browser, with the version, the
system, the CPU and the kind of audio host filled in (and after a crash the plugin names and the error message, with
folders removed). The person reads and edits the form and submits it, or closes it; no device name, file path, user name
or project name is ever put in. See [DECISIONS.md](DECISIONS.md#dr-the-program-collects-nothing-and-reports-nothing-feedback-and-problems-are-github-issues-the-person-writes-and-sends).

## For developers

The documents below are for people who build, extend or test Atomik Rack.

| Document | What it covers |
|---|---|
| [BUILDING.md](BUILDING.md) | Building from source on Windows, macOS and Linux (and the optional ASIO build), running the example projects, rendering with `atomik-render`, the hard invariants, the crate map and the checks CI runs. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The crates and their dependency rule, data flow (patch to WAV, project open and live sync, import, playback, streaming, recording, save and bounce), the engine, the threading model, plugin hosting, the keymap, the file browser, and how each hard invariant (real-time safety, determinism, graph validity, originality) is enforced. |
| [DEVICES.md](DEVICES.md) | Reference for every built-in device: sockets, parameters, ranges, behaviour and limits. |
| [EXTENDING.md](EXTENDING.md) | How to write a new device with `atomik-device-sdk`: the contract, parameters, notes, testing with the harness, and a checklist. |
| [TESTING.md](TESTING.md) | How to run the quality gates and the tests, the allocation guard, determinism tests, golden files and how to regenerate them, plugin tests, and the hardware and manual tests. |
| [MCP.md](MCP.md) | The `atomik-mcp` server for QA: how to build and connect it, its tools (bounce, audio analysis and comparison, a headless app session with commands, input, texts and screenshots), the QA recipes a change is expected to follow, and how to add a tool. |
| [TAB.md](TAB.md) | The guitar tab user guide: the 24 instruments and their tunings, importing Guitar Pro, MusicXML, ASCII tab and chord sheets, exporting MusicXML, text and PDF, the Tab Editor, the Chord Sheet pane, practice (speed, count-in, loop, speed trainer, listen and grade), the fretboard, the Chord Trainer, the Plucked Strings sound, the exercises, troubleshooting and a table of the commands. |
| [DEPENDENCIES.md](DEPENDENCIES.md) | The deliberate dependency pins and why, the duplicate versions that are skipped, the advisory ignores with their review dates, and the quarterly upgrade pass. |
| [DECISIONS.md](DECISIONS.md) | The decision log: design questions that shape several pieces of work (plugin batching, ASIO licensing, delay compensation, patch format, modulation, note naming, format cadence and others), with the options, the implications and the status of each. |
| [KEYBOARD.md](KEYBOARD.md) | The keyboard reference. Generated by `atomik --print-keymap`; a test keeps it equal to the program output (regenerate with `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-app --lib cli::`). |

Other documents:

- [../README.md](../README.md): overview, features, build and run instructions.
- [../CONTRIBUTING.md](../CONTRIBUTING.md): the original work policy, DCO sign-off, workflow and rules.
- [../ROADMAP.md](../ROADMAP.md): what is planned (intentions, not promises).
- [../CHANGELOG.md](../CHANGELOG.md): release notes.
- [../examples/README.md](../examples/README.md): the example projects and patches.
- [../SECURITY.md](../SECURITY.md) and [../CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md), [../SUPPORT.md](../SUPPORT.md).
- [RELEASING.md](RELEASING.md): how a release is prepared, tagged and built.
