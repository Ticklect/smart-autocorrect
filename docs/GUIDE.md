# Smart Autocorrect guide

Fixes clear typos as you type, in nearly every Windows app, like a phone keyboard. It also tidies capitals and full stops, joins words split by a stray space (`hav e`), and looks again at the word before when the next one shows it was wrong (`its a` becomes `it's a`).

## Using it

Run `smart-autocorrect.exe`. A blue tick appears near the clock (it may be behind the small arrow). Keep the program in a normal folder you can write to, because its settings files sit next to it.

- **Undo a change:** press Backspace straight away. Your own spelling comes back, and that fix is not made again until you restart the program or reload the settings. If one space changed two words, each Backspace undoes one of them. Holding Backspace down only deletes. Undo does not work after Enter or Tab, because the text may already be sent.
- **It learns:** undo the same fix twice, for example today and again after a restart, and it is never made again. Undoing `its` to `it's` only stops that pair, not other fixes to `its`. It does not count when you go straight on deleting the word. Undone capitals and full stops are not learned; those have their own switches.
- **Add a word:** press **Ctrl+Alt+A** after a word, or choose **Add a word** in the menu. A small window opens with the word filled in. Choose *Always change this to* or *Never change this*, then press Enter. Escape closes it. It works at once, for single words of letters, numbers and apostrophes. Pressing the shortcut again while the window is open fills in the newest word, unless you have already typed something there.
- **Menu:** click the blue tick to add a word, pause, start with Windows, open settings, reload settings or exit.

## Changing it

Choose **Open settings** in the menu, edit, save, then choose **Reload settings**.

| Menu item | File | What goes in it |
|---|---|---|
| Settings and apps | `settings.txt` | `on` or `off` for each rule, the shortcut, and the lists of apps |
| My typos | `my_typos.txt` | One per line: `tommorow = tomorrow` |
| Words to leave alone | `ignore.txt` | One word per line |
| Learned from undo | `learned.txt` | Fixes you undid. Delete a line to allow that fix again |

These files can be saved as UTF-8, UTF-16 or old Western Windows text (ANSI). If adding a word would damage a file saved in another way, the file is left alone and a message says so.

If a word is in both `my_typos.txt` and one of the other two, `my_typos.txt` wins. Choosing *Never change this* turns its line in `my_typos.txt` into a note.

A `settings.txt` from version 1 keeps working. Switches it does not have are on. To change one, add its line above the first `[` line:

```
fix wrong real words = on
join split words = on
learn from undo = on
quick add shortcut = Ctrl+Alt+A
```

If another program already uses the shortcut, a message at the tray icon says so. Pick another one, or write `off`. If your keyboard types a letter with AltGr+A, pick another one too.

**Full stops on Enter** (`add full stop when Enter is pressed`, off unless you turn it on): adds `.` or `?` when what you wrote is clearly a whole sentence, and nothing when it is not sure. Search boxes never get one: those of websites, and Windows Search. A search box that does not say it is one, neither in its type nor in its name, cannot be recognised. It also needs the check for password boxes to be on.

## When it does nothing

- **Password boxes and browser address bars.** Password prompts inside a terminal cannot be recognised; add the terminal to `[do nothing in these apps]` if that matters to you.
- **Anything that is not a text box**: lists, buttons, menus, read-only pages, games.
- **Programs running as administrator**, unless this one is too.
- **When it is not sure** what is before the cursor or what kind of box it is in, such as in an app that does not say. The first word after a click, Tab or Enter needs the most certainty, so that is the word most likely to be left alone.
- **Web addresses, file names, @names and #tags.** Because of this, a word followed by a full stop is fixed when you press space or Enter after it.
- **On Enter in Excel, File Explorer and code editors**, because Enter may be accepting a suggestion. A word is fixed on space or a comma there. Tab does not fix words in these apps or in terminals.
- Chinese, Japanese and Korean keyboards, and the apps you list. Common games are already on the list.

In terminals and code editors only typos are fixed. It does not change earlier words there, and does not learn from undo or offer words to add, because it does not check boxes there.

It never goes back over punctuation or a new line, into a word it already fixed, or into a word you undid or told it to leave alone. In apps that do not say what is in a text box, and everywhere if you switch off the check for password boxes, it only fixes the word you just typed.

## Privacy

It has no network code. What you type is only kept in memory (about the last line) and is not saved, with one exception: when you undo a fix, that word is written to `learned.txt` on this PC. Nothing from password boxes, or from boxes it is not sure about, is ever written or offered.
To spot password boxes it asks Windows about the box you are typing in. This can make browsers turn on their accessibility features, which use a little more memory. You can switch it off in `settings.txt`.

## For developers

```
cargo test -p smart-autocorrect
cargo build --release -p smart-autocorrect
smart-autocorrect.exe --live-test
smart-autocorrect.exe --idle-test
```

To check box recognition in a real browser, set `TEST_BROWSER` to a Chromium-based browser and run `cargo test -p smart-autocorrect -- --ignored browser --nocapture`. It opens a throwaway window for about 17 seconds and types nothing.

The live test opens a small window, types made-up words into it for about 50 seconds and writes `live-test-result.txt` next to the program. It acts only in its own window and stops if you type, click or switch away. Exit the running copy first; the test refuses to start next to it. If it does not start by itself, click on its window once.

`--idle-test` runs everything, tray icon included, but never changes any text. It is for measuring memory and CPU.
