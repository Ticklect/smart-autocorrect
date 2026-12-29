<p align="center">
  <a href="https://cdn.jsdelivr.net/gh/Ticklect/smart-autocorrect@1de3d3c00b/assets/promo.mp4"><img src="assets/preview.webp" alt="Smart Autocorrect fixing typos as they're typed. Click to watch the video." width="100%"></a>
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="https://cdn.jsdelivr.net/gh/Ticklect/smart-autocorrect@1de3d3c00b/assets/promo.mp4"><b>Watch with sound</b></a> ·
  <a href="#make-it-yours"><b>Make it yours</b></a> ·
  <a href="docs/GUIDE.md"><b>Guide</b></a>
</p>

Your phone fixes your typing. Your PC doesn't. Smart Autocorrect is a small Windows 11 app that sits by the clock and fixes typos in nearly every app: browsers, chats, notes, documents.

| You type | You get |
|---|---|
| `i definatly didnt recieve it` | `I definitely didn't receive it` |
| `I got it form you` | `I got it from you` |
| `i hav e it now` | `I have it now` |
| `we went to there house` | `we went to their house` |
| `yo idk tho` | `yo idk tho` |
| `this is sooooo good` | `this is sooooo good` |

It leaves slang, stretched words and anything it isn't sure about as you typed them. It works in English, American or British.

## Get started

1. [Download](../../releases/latest) `smart-autocorrect.exe` and move it into its own folder, such as one in Documents. It keeps its settings files next to it. (The zip is the same program with the guide and licences.)
2. Open it. A blue tick appears near the clock, maybe behind the small arrow.
3. Click the tick and choose **Start with Windows** if you want it always on.

Windows may warn you the first time, because the app isn't signed. If you'd rather not trust a download, [build it yourself](#build-it-yourself).

**Three things worth knowing**

- **Wrong fix?** Press Backspace straight away and your spelling comes back. Undo the same fix twice and it's never made again.
- **Ctrl+Alt+A** after a word adds it to your own list: always change it, or never touch it.
- **Full stops on Enter** are off at first. Turn on `add full stop when Enter is pressed` in the settings and finished sentences get a `.` or `?`.

The [guide](docs/GUIDE.md) covers every setting, and when the app stays out of the way.

## Make it yours

The app works for anyone as it comes. It gets better when it knows the typos *you* make. Your words go in two text files next to the program, so nothing has to be rebuilt:

- `my_typos.txt`: what to fix, one per line, like `tommorow = tomorrow`
- `ignore.txt`: words to never touch, one per line

You can fill them in yourself, or let an AI agent that can read files on your PC (Claude Code, Codex and so on) find them. Open the app once so the files exist, start your agent in that folder, and paste this:

```text
Personalise Smart Autocorrect for me. It is in this folder.

1. Ask me which chats, threads or documents you may read. Only read those,
   and only use messages I typed myself. Skip code, links, logs, passwords
   and text I pasted from somewhere else.
2. Find the words I misspell. Read the whole sentence to work out what I
   meant.
3. A typo belongs in my_typos.txt, one per line, as: typo = correct word
   Only pick it if all of these are true:
   - I made it at least twice, or it is an obvious slip (teh, becuase)
   - there is only one word I could have meant
   - the typo is not itself a real word, a name or slang
4. Leave out random key mashing and words I stretched on purpose. For
   example, do not add "nerrrlrly = nearly" or "sooooo = so". If you are
   not sure, leave it out. A wrong fix is worse than a missed typo.
5. Names, slang, games and project words I use on purpose belong in
   ignore.txt, one per line.
6. Keep everything already in both files, and change nothing else.
7. Show me both lists first, with the ones you were unsure about listed
   separately. Save only after I say OK. Then tell me to click the blue
   tick near the clock and choose Reload settings.
```

Your agent's AI provider will see the messages it reads, so only point it at things you're happy to share. The app itself never sends anything.

## Privacy

An autocorrect has to see what you type, so here is exactly what this one does:

- It has no network code. Nothing you type leaves your PC.
- What you type is only kept in memory, about the last line of it.
- The only words it saves are ones you add, and fixes you undo (in `learned.txt`, next to the program).
- It stays out of password boxes and browser address bars. It can't recognise a password prompt inside a terminal, but you can switch it off for any app.

Because it watches the keyboard, some antivirus programs may be suspicious of it. All the code is here to check.

## Good to know

- **It's new.** It has been tested in its own test window and in a Chromium-based browser, not in every app. If letters go missing or a fix lands in the wrong place, please [open an issue](../../issues) and name the app.
- It does nothing in common games, remote desktops and password managers. You can change that list.
- It can't type into programs that run as administrator, unless it does too.
- Other languages aren't supported.

## Build it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```
cargo build --release
cargo test --release
```

The program is then `target/release/smart-autocorrect.exe`. `engine/` decides what to fix. `app/` handles the keyboard, the tray icon and the settings.

## Licence

The code is under the [MIT licence](LICENSE). The dictionaries and word lists are other people's work under their own licences, some of which ask you to share changes the same way. See [third-party notices](THIRD-PARTY-NOTICES.md).

Music in the video: ["Everyday (Original Mix)"](https://www.jamendo.com/track/1674217) by Spencer Newton, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), shortened and mixed with sound effects.
