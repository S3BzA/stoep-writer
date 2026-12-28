//! A made-up novel of sixteen chapters, long enough for its stats to have
//! something to show. The same every time.

const SLOW: [&str; 16] = [
    "The wind came over the koppies before the rain did, and Thandi knew better than anyone what it carried with it.",
    "Behind the farmhouse the windmill turned and turned, though there had been no water under it since the winter.",
    "Every evening the dust settled on the stoep, on the chairs and the cups and the old radio, and every morning somebody swept it away.",
    "Pieter had been gone for four years, and the road he left by was still the only road there was.",
    "She remembered the orchard as it had been when her mother was alive, with bees in it, and ladders, and children who should have been at school.",
    "Out past the last fence the veld went on until it was sky, and no one had ever put up a sign to say where the one ended.",
    "The kitchen smelled of paraffin and oranges, as it always had, and the clock above the stove was eleven minutes slow.",
    "By the time the lamp was lit the whole valley had gone blue, and the river was only a sound somewhere below the willows.",
    "Oupa Dawid kept his tools in a cupboard with glass doors, and he could tell from across the yard if one of them had been moved.",
    "There were letters in the bottom drawer that nobody had opened, and nobody had thrown them away either.",
    "It was the kind of heat that made the dogs lie down in the shadow of the bakkie and not get up for thunder.",
    "Naledi drove slowly over the bridge with the windows open, listening to the planks complain one after the other.",
    "All that summer the river was a rumour, and the farmers stood on the bridge on Sundays and looked down at the stones.",
    "Lindiwe said that a house remembers who was unkind in it, and that this one had a good memory and a leaking roof.",
    "Somebody had painted the gate green a long time ago, and the paint came off on your hands like pollen.",
    "The church bell rang for no reason they could think of, and afterwards the quiet was larger than before.",
];

const QUICK: [&str; 14] = [
    "Nothing moved.",
    "The kettle sang.",
    "Pieter turned suddenly.",
    "She ran.",
    "Rain, at last.",
    "The door banged.",
    "Nobody answered.",
    "He just looked at her.",
    "Then the lantern went out.",
    "Thandi waited.",
    "It was very dark.",
    "A dog barked, twice.",
    "Naledi laughed.",
    "The river was rising.",
];

const TALK: [&str; 14] = [
    "“You came,” said Thandi.",
    "“I said I would.” Pieter put his hat down on the table.",
    "“They said on the radio it would break by Friday.”",
    "“They said that last year too,” said Naledi.",
    "“Is there coffee?”",
    "“There is always coffee. Sit down. You look like something the river left behind.”",
    "“I don’t think he is coming back,” she said, “and I don’t think you do either.”",
    "“Ask your grandfather,” said Lindiwe. “He was there.”",
    "“Leave the windmill alone,” said Oupa Dawid. “It knows what it is doing.”",
    "“What did the letter say?”",
    "“Nothing. That was the trouble with it.”",
    "“We could sell,” said Pieter. “We could just sell, and go.”",
    "“And who would sweep the stoep?”",
    "“Listen,” said Naledi. “Rain.”",
];

const NAMES: [&str; 16] = [
    "The Windmill",
    "Dust",
    "What the Radio Said",
    "Oranges",
    "The Green Gate",
    "Four Years",
    "A House Remembers",
    "Friday",
    "The Bottom Drawer",
    "Bees",
    "The Bridge",
    "Paraffin",
    "Eleven Minutes Slow",
    "Thunder",
    "The River",
    "Rain",
];

/// The whole book, as it is kept on disk.
pub fn manuscript() -> String {
    let mut seed: u64 = 7;
    let mut roll = move |sides: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % sides
    };
    // How many paragraphs a chapter has, and how much of it is slow, or talk,
    // out of ten.
    let shapes = [
        (34, 7, 2),
        (22, 8, 1),
        (28, 4, 5),
        (40, 5, 4),
        (18, 6, 2),
        (46, 6, 3),
        (30, 7, 2),
        (12, 2, 3),
        (36, 5, 4),
        (44, 6, 3),
        (26, 3, 5),
        (31, 6, 2),
        (38, 5, 4),
        (20, 1, 4),
        (52, 3, 4),
        (24, 6, 3),
    ];
    let mut out = String::new();
    for (i, (paragraphs, slow, talk)) in shapes.into_iter().enumerate() {
        out += &format!("# {}\n\n", NAMES[i]);
        if NAMES[i] == "The Bridge" {
            out += "A heron stood in the shallows below the bridge, as grey as the stones. Nobody \
                    spoke. The heron did not look up, and then it was gone.\n\n";
        }
        for _ in 0..paragraphs {
            let kind = roll(10);
            // Some people are only in part of the story.
            let fits = |line: &str| {
                !(line.contains("Lindiwe") && i < 6)
                    && !(line.contains("Dawid") && (4..11).contains(&i))
                    && !(line.contains("Naledi") && (i < 2 || i == 8 || i == 9))
            };
            if kind < talk {
                for _ in 0..3 {
                    let line = TALK[roll(TALK.len())];
                    if fits(line) {
                        out += &format!("{line}\n\n");
                    }
                }
                continue;
            }
            let (bank, lines) = if kind < talk + slow { (&SLOW[..], 4) } else { (&QUICK[..], 5) };
            let chosen: Vec<&str> =
                (0..lines).map(|_| bank[roll(bank.len())]).filter(|l| fits(l)).collect();
            out += &format!("{}\n\n", chosen.join(" "));
        }
    }
    out
}
