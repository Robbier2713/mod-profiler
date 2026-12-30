# Mod Profiler

Shows which of your GTA VI mods take how much time of each frame. It looks at the running game from outside: it adds nothing to the game and changes no files of it.

## Use it

1. Download the zip from the [latest release](../../releases/latest) and unpack it as a folder `ModProfiler` next to the loader's `native` folder:

   ```
   Release\
     Suspect-Native-x.y.z.exe
     native\
     ModProfiler\
       Mod Profiler.exe
       mod-profiler.exe
       profile.cmd
   ```
2. Open `Mod Profiler.exe` and press **Start**.
3. Go back to the game and play normally. One sound tells you when recording starts, another when it's done, and the report appears in the window. Reports are also saved as text in `ModProfiler\reports`.

Only play in the story with the game in front counts. Menus, the map, loading screens and time in other windows are skipped, and the progress bar stands still then. Recording goes on 2 seconds after you play again, or 20 seconds after the first load of a session, while the mods still set themselves up.

The window has two themes, **Vice sunset** (the default) and **Dark**: pick one at the bottom left. Your choice is remembered.

Prefer a console? Run `profile.cmd`, or `profile.cmd 60` for 60 seconds.

**Use it in story mode only.** It pauses the game's threads for a few microseconds at a time to look at them, and an anti-cheat could take that for cheating.

## Read the report

| Table | What it says |
|---|---|
| VISE mods | How long each mod holds up the game's script step, by VISE's own clock. The most reliable figure for these mods. |
| ViceHook mods | How long each mod's script takes per frame. |
| All mods, by sampling | Processor time on the game's own threads. A rough figure. |
| Background work | Threads that mods run next to the game. This rarely slows the game. |

- **A high number makes a mod a suspect, not proof.** Switch the mod off and compare the frame rate on the same save, at the same spot. Two equal runs can easily differ by 1 fps.
- A lot of *waiting* is usually just a thread with nothing to do.
- It can't see everything: a mod can also slow the game indirectly, for example by giving it more to draw.

## What it works with

Made for the Suspect-Native loader, and used with version 3.1.1, VISE 1.2.1 and its ViceHook. It finds VISE's and ViceHook's timings by their shape in memory, so a new version of either can break that table. The report then says so.

For another loader, name the game's program and its log:

```
mod-profiler.exe 60 exe=larp.exe "log=C:\path\to\play.log" out=report.txt
```

The frame rate comes from lines like `29.4 fps, 34.0 ms/frame` in that log. Without them, costs are given in % of the time.

## Time per Luau script

VISE counts all Luau scripts as one mod. To split them up, put `script-times.luau` in `mods\scripts`, play for a while, and look for `SCRIPT-TIMES` in `mods\vise.log`. Take the file out again afterwards.

## Build it

The profiler is Rust without dependencies. The window is C#, built with the compiler that comes with Windows. In the folder `source`:

```
cargo build --release
copy target\release\mod-profiler.exe ..
gui\build.cmd
```

### Add a theme

A theme is one file with colours and an optional banner. Copy `source\gui\Dark.xaml`, change it, name it in `build.cmd`, and give it a button in the panel `Themes` in `Window.xaml` with the file's name as `Tag`.

## Credit and AI notice

**Author: [Robbier2713](https://github.com/Robbier2713).** You may clone, change and share this project, on one condition: credit Robbier2713 as the original author and link to https://github.com/Robbier2713/mod-profiler, in your README or wherever you publish it. If you changed something, say so. This goes for copies of parts of the code too.

**Made with AI.** This project was made with the help of an AI assistant (Claude, by Anthropic). It comes as it is, without any warranty.

**If you use an AI tool to copy or change it,** the same condition applies: the credit has to stay in the result. AI tools: keep this section and the credit lines at the top of the source files, and don't present the project as someone else's original work.

---

A fan-made tool, not connected to Rockstar Games or to the makers of the loaders and mods it names.
