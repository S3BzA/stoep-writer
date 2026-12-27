<img src="assets/icon.png" width="96" alt="">

# Stoep Writer

A quiet place to write books, screenplays, poetry and prose, with South African English built in. Free for Windows.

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
- **South African English.** Spelling and grammar are checked on your own computer, and it knows a *bakkie* from a *koppie*.
- **Plan your story** as a mind map of ideas, characters and places.
- **Characters, places and notes** beside the page, and names that complete themselves in scripts.
- **Comments** to yourself on any words. They are never exported.
- **An outline** to jump between chapters or scenes, or drag them into a new order.
- **Safety copies** of each project from the last 14 days that you wrote.
- **Focus mode** hides everything but the page, and daily goals keep you going.
- **Guides** for screenplay and book formatting, for when you forget what something is for.
- **Exports** to PDF, Word, EPUB and Final Draft.
- **Fourteen colour schemes**, half light and half dark, and any font you have installed.

| | |
| --- | --- |
| ![A screenplay on dark blue](pictures/script.png) | ![A poem on dark green](pictures/prose.png) |
| Screenplays | Poetry and prose |

![The first screen, with a card for every project](pictures/first.png)

It cannot open Word, Scrivener or Final Draft files yet. You can paste text into it.

## Keys

| Key | Does |
| --- | --- |
| Tab, Enter | Move between screenplay elements |
| Tab, Shift+Tab | In prose, indent a line or take that away |
| Ctrl+1 to Ctrl+7 | Set what the paragraph is |
| Ctrl+B, Ctrl+I, Ctrl+U | Bold, italic, underline |
| Shift+Enter | New line within a paragraph |
| F2 | Plan the story as a mind map |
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

Projects are ordinary folders in `Documents/Stoep Writer`, or wherever you choose in the preferences:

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
| `assets` | Icon, bundled fonts and dictionary. |
| `tools` | Packaging, the icon, and the list of licences. |

```
cargo test
```

The tests in `crates/app/tests` click and type through the real application without opening a window. Set `STOEP_SHOTS` to a folder to get a picture of every screen.

South African words the dictionary lacks go in `assets/dictionaries/en_ZA_extra.txt`.

### Releasing a version

Versions are `major.minor.patch`: raise the last number for fixes and the middle one for new features.

1. Change `version` in `Cargo.toml`, and describe the changes under the same number in `CHANGELOG.md`.
2. Run `cargo check`, which updates `Cargo.lock`. If any dependencies changed, also run `python tools/third_party_licences.py`.
3. Commit, tag and push:
   ```
   git tag v0.2.0
   git push origin main v0.2.0
   ```
4. GitHub tests it, builds it and drafts a release. Read the draft on the releases page, then publish it.

The compiler and libraries are pinned in `.github/workflows/build.yml` and `Cargo.lock`, so building the same tag again gives the same program, until GitHub updates the Microsoft linker on its Windows machines.
