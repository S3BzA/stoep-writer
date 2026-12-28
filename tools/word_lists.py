"""Makes the Afrikaans and isiZulu word lists in assets/dictionaries.

    python tools/word_lists.py path/to/lexicons.zip

The zip file is "Multilingual spelling checker lexicons" by CTexT, from
https://hdl.handle.net/20.500.12185/694 (Creative Commons Attribution 4.0).

Each list holds three parts with an empty line between them: ordinary words,
words that need their capitals, and words to accept but never suggest.

isiZulu builds words from parts, so no list can hold them all. zu_swaps.txt
says which beginnings and endings can take each other's place, learnt from the
list itself: "u" and "no" swap, since umasipala and nomasipala are both words,
and so are a great many other such pairs.
"""

import gzip
import sys
import zipfile
from collections import Counter, defaultdict
from itertools import combinations
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "assets/dictionaries"
SHORTEST = 3
# Right, but too rare in the list to be learnt from it: kwi- goes with
# borrowed words, as in kwikhompyutha.
MORE_SWAPS = [("i", "kwi")]


def read(lexicons, language, kind):
    text = lexicons.read(f"lexicons/{language}/{kind}.{language}.txt").decode("utf-8-sig")
    return {line.strip().replace("’", "'") for line in text.splitlines() if line.strip()}


def swaps(words, longest, common, at_start):
    """Pairs of beginnings (or endings) that often take each other's place."""
    seen = defaultdict(list)
    for word in words:
        for n in range(min(longest, len(word) - SHORTEST) + 1):
            cut = n if at_start else len(word) - n
            start, end = word[:cut], word[cut:]
            seen[end if at_start else start].append(start if at_start else end)
    uses = Counter(part for parts in seen.values() if len(parts) > 1 for part in parts)
    pairs = Counter()
    for parts in seen.values():
        parts = sorted(p for p in parts if uses[p] >= common)
        for a, b in combinations(parts, 2):
            # Parts that share the letter next to the rest are longer than they need to be.
            if a and b and (a[-1] == b[-1] if at_start else a[0] == b[0]):
                continue
            pairs[a, b] += 1
    return sorted(pair for pair, n in pairs.items() if n >= common)


def main():
    with zipfile.ZipFile(sys.argv[1]) as lexicons:
        for language in ("af", "zu"):
            ordinary, capitals, short, offensive = (
                read(lexicons, language, kind)
                for kind in ("lowercase", "uppercase", "abbreviations", "offensive")
            )
            # The full stop of "Mnu." is not part of the word.
            short = {s.rstrip(".") for s in short if " " not in s}
            ordinary |= {s for s in short if s.islower()}
            capitals |= {s for s in short if not s.islower()}
            offensive -= ordinary | capitals
            by_bytes = lambda words: sorted((w for w in words if w), key=lambda w: w.encode())
            text = "\n\n".join("\n".join(by_bytes(p)) for p in (ordinary, capitals, offensive))
            with open(OUT / f"{language}.txt.gz", "wb") as file:
                file.write(gzip.compress(text.encode(), 9, mtime=0))
            print(language, len(ordinary), len(capitals), len(offensive))
            if language == "zu":
                words = [w for w in ordinary if w.isalpha() and w.isascii()]
                lines = [f"{a}- {b}-" for a, b in swaps(words, 10, 100, True) + MORE_SWAPS]
                lines += [f"-{a} -{b}" for a, b in swaps(words, 6, 300, False)]
                (OUT / "zu_swaps.txt").write_text("\n".join(lines) + "\n", "utf8", newline="\n")
                print("swaps", len(lines))


main()
