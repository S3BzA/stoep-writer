<img src="assets/icon.png" width="96" alt="">

# Stoep Writer

A quiet place to write books, screenplays, poetry and prose, with spelling in South African English, Afrikaans and isiZulu. Free for Windows.

A *stoep* is the veranda at the front of a South African house, where people sit and tell stories.

**[Download the latest version](https://github.com/S3BzA/stoep-writer/releases/latest)**

![A novel in Stoep Writer, with its chapters listed beside the page](pictures/book.png)

You write, and Stoep Writer sets the page. It works without the internet, without an account, and nothing you write leaves your computer.

## Getting started

You need a 64-bit computer with Windows 10 or 11. There is nothing to install.

1. On the [download page](https://github.com/S3BzA/stoep-writer/releases/latest), under **Assets**, click the file that ends in `windows-x64.zip`.
2. Open your Downloads folder, right-click the file and choose **Extract All**.
3. Open the new folder and double-click **stoep-writer**.

To find it easily later, right-click it on the taskbar while it is open and choose **Pin to taskbar**.

### If Windows warns you

The first time, Windows may say **“Windows protected your PC”**. It does that for new programs whose maker has not paid for a certificate, and Stoep Writer is one. If you downloaded it from this page, click **More info**, then **Run anyway**.

If Windows blocks it without that choice, Smart App Control is on. Stoep Writer cannot run on that computer for now, and I do not suggest turning that protection off for it.

To be sure that the file is the one published here, compare its SHA-256 checksum with the one beside it on the download page:

```powershell
Get-FileHash stoep-writer-*-windows-x64.zip
```

### Newer versions

Stoep Writer never goes online by itself, so it won’t tell you about a new version. Click **Help**, then **Get the latest**, to look for one. Your projects are kept elsewhere, so you can simply replace the old folder.

## What it does

- **Real pages for every kind of work.** Books look like a paperback or a standard manuscript. Screenplays follow the industry layout: 12 point Courier, about a minute of screen time per page, with (MORE) and (CONT’D) added where a speech crosses a page. Prose, for poetry and looser pieces, keeps every line and gap just as you type it.
- **Formats while you type.** Start a line with `INT.` and it becomes a scene heading. A name leads to dialogue, and an empty line in a book becomes a scene break.
- **South African English, Afrikaans and isiZulu.** Spelling is checked on your own computer, and it knows a *bakkie* from a *koppie*. Choose a language for each project, and allow words from the others if you mix them. Grammar is checked in English only.
- **Plan your story** as a mind map of ideas, characters and places.
- **Stats** for a book: chapter lengths, pace, who appears where, a word cloud, a writing calendar and a few things just for fun. Click nearly anything to go to that place in the book, or share the word cloud as a picture.
- **Characters, places and notes** beside the page, and names that complete themselves in scripts. Give a character nicknames, and the stats count those too.
- **Comments** to yourself on any words. They are never exported.
- **An outline** to jump between chapters or scenes, or drag them into a new order.
- **Shelves** for your projects, which you can also search, sort and narrow down to books, screenplays or prose.
- **Safety copies** of each project from the last 14 days that you wrote.
- **Find and replace**, with a choice to find only whole words, so that *he* does not find *the*.
- **Focus mode** hides everything but the page, and daily goals keep you going.
- **Guides** for screenplay and book formatting, for when you forget what something is for.
- **Share** a poem or a quote as a picture to post online, in any of the colour schemes.
- **Exports** to PDF, Word, EPUB and Final Draft.
- **Fourteen colour schemes**, half light and half dark, and any font you have installed.

It cannot open Word, Scrivener or Final Draft files yet. You can paste text into it.

## A look around

Click a picture to see it larger.

| | |
| --- | --- |
| ![A screenplay on dark blue](pictures/script.png) | ![A poem on dark green, with lines set in from the edge and centred](pictures/prose.png) |
| **Screenplays** in the industry layout | **Poetry and prose**, with every gap where you put it |
| ![A mind map that links characters, places and ideas](pictures/plan.png) | ![A page with three highlighted phrases, and the comments about them in a list](pictures/comments.png) |
| **Plan** a story as a mind map | **Comments** to come back to later |
| ![An Afrikaans page with a menu of suggestions for a misspelt word](pictures/spelling.png) | ![A window that turns a poem into a green picture, with choices of shape and colour](pictures/share.png) |
| **Spelling** in English, Afrikaans and isiZulu | **Share** your words as a picture |
| ![A cheat sheet open beside a screenplay](pictures/guide.png) | ![A dark page on its own, with one paragraph lit and the rest faded](pictures/focus.png) |
| **Guides** to formatting while you write | **Focus mode**, for only the page |
| ![Preferences, with fourteen colour schemes and a choice of fonts](pictures/colours.png) | ![The first screen, with projects grouped on shelves and a box to search them](pictures/first.png) |
| **Colours and fonts** to suit you | **All your projects** in one place, on shelves |
| ![A page with a character’s note beside it: her name, her nicknames and a few lines about her](pictures/notes.png) | ![A pink page with a search for the word he, which is marked in two places](pictures/find.png) |
| **Notes** on characters, with their nicknames | **Find** whole words only |

### Your book from a distance

Every book has a page of stats. Press F3 to see it.

| | |
| --- | --- |
| ![A bar for each chapter, showing its length and how much of it is talking, above a line for the pace](pictures/stats.png) | ![A dark green page with a grid of characters and chapters, and lines between people who share chapters](pictures/people.png) |
| **The shape of the book:** chapters, talking and pace | **The people:** who appears where, and with whom |
| ![A word cloud on pale blue, above bars for the words used most without noticing](pictures/words.png) | ![A calendar of a year on pale green, with darker squares for days of more writing, and records below it](pictures/habit.png) |
| **Your words:** a cloud, and the ones you lean on | **Your writing habit:** a calendar, records and a finish date |

## Planned

- **More languages.** Spelling for more of South Africa’s languages.

There is no date for this yet.

## Keys

| Key | Does |
| --- | --- |
| Tab, Enter | Move between screenplay elements |
| Tab, Shift+Tab | In prose, indent a line or take that away |
| Ctrl+1 to Ctrl+7 | Set what the paragraph is |
| Ctrl+B, Ctrl+I, Ctrl+U | Bold, italic, underline |
| Shift+Enter | New line within a paragraph |
| F2 | Plan the story as a mind map |
| F3 | Stats, for a book |
| Ctrl+M | Comment on the selected words |
| F4, Shift+F4 | Next comment, the one before |
| Ctrl+F, Ctrl+H | Find, replace |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+E | Export |
| Ctrl+\ | Show or hide the sidebar |
| Ctrl+, | Preferences |
| Ctrl++, Ctrl+-, Ctrl+0 | Page size on screen |
| F1 | Help, the cheat sheet or the formatting slides |
| F11, Esc | Enter, leave focus mode |

Right-click an underlined word for suggestions, and right-click a project for more options.

## Where your work lives

Projects are ordinary folders in `Documents/Stoep Writer`, or wherever you choose in the preferences. Each is named after its title, and if you change the title, the folder follows when you go back to your projects:

```
The Long Dry/
  manuscript.md         the text: Markdown for books and prose, Fountain for scripts
  project.toml          title page, page format, word target
  plan.toml             the mind map, once there is one
  comments.toml         your comments, once there are any
  progress.toml         words written per day
  notes/                one Markdown file for each note
  Safety copies/        the project as it was before each day's writing
```

Work is saved a moment after you stop typing. Deleted projects and notes go to the recycle bin. To bring back a safety copy, right-click the project on the first screen.

Safety copies are on the same computer, so please also keep a backup of the whole folder somewhere else.

## Questions and problems

Please [report a problem](https://github.com/S3BzA/stoep-writer/issues) with what you did, what happened and your version, which is at the bottom of **Help**. Don’t include anything you have written that you want to keep private, since anyone can read these reports.

Ideas are welcome there too. This is a personal project, so I don’t accept code.

## Licence

Stoep Writer is free to use, and everything you write with it is yours. It is not open source: please don't copy, change, share or sell the application or its code. To share it, link to this page. The full terms are in [LICENSE.md](LICENSE.md).

## Credits

- [Courier Prime](https://quoteunquoteapps.com/courierprime/) and [EB Garamond](https://github.com/octaviopardo/EBGaramond12), both under the SIL Open Font License.
- The South African English dictionary from [LibreOffice](https://github.com/LibreOffice/dictionaries/tree/master/en), under the LGPL 2.1. See its README in `assets/dictionaries`.
- The Afrikaans and isiZulu word lists by [CTexT](https://humanities.nwu.ac.za/ctext) at North-West University, published by [SADiLaR](https://hdl.handle.net/20.500.12185/694), under the Creative Commons Attribution 4.0 licence. They were adapted for Stoep Writer.
- Grammar checking by [Harper](https://writewithharper.com), under the Apache License 2.0.

The full list, with every licence, is in [THIRD_PARTY_LICENCES.txt](THIRD_PARTY_LICENCES.txt).

---

# How it is made

The rest is about the code, which is here for anyone who is curious.

## Building it

You need [Rust](https://rustup.rs) 1.95 or later, and the "Desktop development with C++" part of the Visual Studio Build Tools.

```
cargo run --release -p stoep-writer
```

To build the same package that people download, use `tools/package.ps1`. It puts a zip file in `target/package`.

Set the environment variable `STOEP_HOME` to keep preferences and projects together in another folder, for testing or on a memory stick.

## Finding your way

| Part | Holds |
| --- | --- |
| `crates/core` | Text model, editing, page layout, proofreading, files and exports. Knows nothing about windows. |
| `crates/app` | The interface, drawn with [egui](https://github.com/emilk/egui). |
| `assets` | Icon, bundled fonts and dictionaries. |
| `tools` | Packaging, the icon, the word lists, and the list of licences. |

```
cargo test
```

The tests in `crates/app/tests` click and type through the real application without opening a window. Set `STOEP_SHOTS` to a folder to get a picture of every screen.

Words that a dictionary lacks go in `en_ZA_extra.txt`, `af_extra.txt` or `zu_extra.txt`, in `assets/dictionaries`.
