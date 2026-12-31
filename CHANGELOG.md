# Changelog

## 0.19.1 (2026-12-31)

- **Fixed: the drop of `forge.icon.gem` was not a drop.** Its cone was upside down, so from 16 pixels on the icon was a vase
  with a wide flat top. It is now a disc and the cone tangent to it, ending in a point.
- **Fixed: the tips of the diamond left the canvas** at 47 pixels and at most sizes above, and lost their outline. It now fits at
  every size, so it is about 4% smaller.
- `forge.icon.gem` is version 2: a drop or a diamond recorded before has other pixels, and `verify` asks to record it again.
  The round, square and hexagonal gems do not change. New tests check the five outlines at every size from 8 to 128.

## 0.19.0 (2026-12-31)

- **New generator `data.table`: charts of tables, logs and measurements, their claims checked first.** Reads a CSV with a
  header or JSON Lines, keeps the records that meet `where` (`status>=500; time>=2026-03-01; path~login`), groups them in
  intervals of numbers or of ISO 8601 times (`bin`, `agg`) and draws up to 8 series as lines, steps, bars or points. The
  recipe's `claims` (`max(ms)<=250; rows=1440`) must hold of the values drawn, or nothing is drawn.
- **New generator `data.bytes`: the bytes of any file**, by value, by class or by repeated blocks, in rows or along a
  Hilbert curve, with `size`, `distinct`, `blocks`, `repeats`, `entropy` and `chi2` as claims. The gallery shows the same
  picture encrypted with AES in ECB mode (992 of 1,024 blocks repeat) and in CTR mode (none does).
- **`data.rank` can state the rank exactly** (`exact: true`): exactfig computes the 2-Selmer bound of y² = x³ − n²x by a
  complete 2-descent and draws the curve only if its points reach it. Compared with PARI/GP 2.19 on the 915 squarefree n
  below 1,500: the same bound on every one.
- **Three formats of scientific programs**: Esri ASCII grid (`.asc`), Matrix Market (`.mtx`) and FITS images (`.fits`), for
  every generator that reads a grid. `.dat` and `.xyz` are read as CSV.
- **`exactfig stream`**: recipes in, figures out, one JSON line at a time, from any program, with the data in the line if
  wanted. **`exactfig export`**: the exact pixels as CSV, NumPy, PPM, text or TikZ. **`exactfig bundle`**: one `.pyz` file with a
  recipe, its data and only the code it needs, which redraws the figure and checks it with Python alone.
- **All of it in Rust too**, with the same pixels, messages and files as Python: 44 generators, 4,367 table, format, descent and
  command-line cases added to the fixtures, and the `exactfig` program with the three new commands.
- **The readers are split by family** (`data/readers/`, `rust/src/dataio/`), with one place for exact fractions
  (`data/exact.py`) and one for conditions and claims (`data/values.py`); repeated code in the Netpbm readers, the
  registry, the fixture writers and the Rust tests is now shared.
- **Fixed: `code_sha256` missed a module that some generators run**: `forge/annotate.py` (its text and lines) for the
  animations, `data.catalog` and `data.dependent3d`, `forge/dependent.py` for the 3D sets, `forge/triangle.py` for
  `data.rank`, `data/` for `math.ulam`, `math.modmult`, `math.fourier` and `anim.epicycles`. A change there would have passed
  without a warning. A test now follows the imports of every generator. The recorded hashes change; no pixel does.
- **Fixed: `verify` said "not in normal form" of an entry recorded before a parameter existed.** It now names the new
  parameters and asks to record it again.
- Control and right-to-left characters in a file's names are shown escaped in messages, or left out of alternative texts.

The rest of this list came before, on the main branch: the Rust port up to the whole command line, and what it uncovered.

- **A logo, drawn with exactfig.** `docs/logo/` holds two `draw.annotate` recipes (the logo, 100 × 24, and its square
  mark, 24 × 24), the SVGs they make and their manifest: a bell curve on a pixel grid with its peak read off both axes.
  CI re-draws them with `verify --strict` like the gallery, so the logo cannot drift from its recipe.

- **Fixed: `crate --date` took other ISO 8601 forms on Python 3.11 and later** (`20260131`, `2026-W05-6`), wrote them
  into the crate as given, and refused them on 3.10; the message always asked for YYYY-MM-DD. It now takes YYYY-MM-DD
  only, on every Python. Without `--date` the date is today's in UTC, not in the machine's time zone, so two people
  describing the same manifest on the same day get the same crate. Found while porting `crate` to Rust.

- **Rust port: the command line** (`cli.py`, `selftest.py`, `pixel/cvd.py`, `provenance/crate.py`, the palette
  functions of `pixel/convert.py`). `cargo build --release` gives an `exactfig` program with every sub-command of
  `python -m exactfig`: render, record, verify, cvd, alt, crate, palette, edit, video, selftest, list and palettes. It
  parses its arguments as argparse does (abbreviations, `--opt=value`, `--`, the same refusals in the same order) and
  prints the same help. 57 command lines, from `list` to an RO-Crate, a k-means palette, an edit that breaks a recipe
  and a self-test against a damaged gallery, give Python's stdout, stderr and exit code, and leave the same bytes in the
  files they write (`cli.txt`). Not compared: `video`, which needs ffmpeg and whose MP4 is not verifiable, and the
  wording of errors that come from the operating system on Windows. The gallery recorded by the Rust program passes
  Python's `verify --strict`, and the gallery recorded by Python passes the Rust one's.

- **Rust port: record and verify** (`provenance/__init__.py`). The crate writes a manifest entry as Python does (the
  normal-form recipe and its hash, the generator's identity, the output's hashes and size, the palette, the budget,
  each input file with its size and what its data hold, the alternative text), records recipes into a manifest
  (rendered twice, written under the manifest's folder, a changed entry keeping up to 20 earlier states in its
  history) and verifies one: the same checks, the same messages, the same report as text or JSON, the same exit
  status. One manifest serves both. The 2,236 recipes that draw in the render fixtures give Python's entry key for key
  (`entry.txt`); a manifest of every kind of file (PNG, SVG, GIF, APNG, MIDI and an image that reads a data file),
  verified as it is and in 30 altered copies (a pixel, a colour outside the palette, partial alpha, the compression,
  a truncated, missing or foreign file, the size, the recipe, the generator's version or source, the alternative
  text, the recorded hashes, the SVG's embedded provenance, a GIF delay, a MIDI byte, the input file, the digest, the
  manifest itself), gives Python's 130 reports character for character (`verify.txt`); and 27 record calls in a row,
  one entry changed until its history is full, leave Python's manifest and log (`record.txt`). The one difference
  is by design: a PNG's compressed bytes. Python compresses with the system's zlib and the crate with its own
  deflate, so their PNG files have the same pixels and different bytes; verify compares pixels, and files recorded by
  Python pass `verify --strict` in the crate.

- The crate lists its generators in Python's order, and names them all when a recipe asks for one that does not exist
  ("known: …"), as Python does: the 42 are ported.

- **Rust port: SVG** (`pixel/svg.py`). An image whose `output` ends in `.svg` is written as Python writes it: the
  same rectangles in the same order, the alternative text as `<title>` and `<desc>`, and the provenance in `<metadata>`
  (the normal-form recipe and its hash, the generator's identity, the exactfig version, the content hash and the input
  files). The 1,859 image recipes that draw in the render fixtures give Python's file byte for byte, and each reads back
  to the pixels, text and provenance it was written with (`svg_render.txt`); the reader gives Python's answer or
  Python's refusal, word for word, on 1,309 files, 6 written by exactfig and the rest altered copies of them (bytes,
  lines, numbers, rectangles, colours and provenance changed; `svg_decode.txt`). On three other seeds, 5,497 SVG
  files and 6,646 normal forms and identities more came out as Python's.

- **Fixed: the SVG reader crashed or answered differently on some altered files.** A provenance nested deeper than
  Python's recursion limit raised RecursionError, and one that was not a JSON object raised AttributeError, instead of
  a refusal; numbers written in other scripts' digits (`width="٣"`) were read as numbers. The reader now takes only
  ASCII numbers of at most 9 digits (exactfig writes at most 65,536), and reads the provenance with the data files' JSON
  reader, moved from `data/io.py` to the new core module `data/jsontext.py` so that `pixel/svg.py` can use it: nesting
  deeper than 64, integers of more than 4,000 digits and lone surrogates are refused there with the same messages on
  every Python. No file exactfig writes is affected; the gallery's SVG reads back as before.

- **Rust port: what a manifest is made of.** The normal-form recipe as `render.normalize` returns it (keys in the same
  order, the seed as given), its `recipe_sha256`, and `render.identity`: a generator's name, version and source hash,
  and a composition's, which cover every layer's generator. While the Python package is the reference, the source
  hash is the one Python takes, over the package's `.py` files (built into the crate by `build.rs`), so a manifest
  written by either is the same file. With them comes `json.dumps` as Python writes it (sorted keys, no spaces, UTF-8,
  floats as `repr`). The 2,233 recipes that draw in the render fixtures give Python's normal form, hash and identity
  (`normal.txt`), and 3,003 random JSON values its canonical bytes (`json_dumps.txt`); a changed Python module is seen.

- **Rust port: the alternative text** (`forge/describe.py`). Every rendering now carries the exact description of what
  it shows (`Rendered.alt`), with the checks its data passed, for every generator, each layer of a composition and the
  MIDI pieces; the registry gains each generator's one-line summary, which the default text starts from. The 2,236
  recipes that draw in the render fixtures (`render_alt.txt`, among them three cut at 1,000 characters after text with
  characters of more than one byte) give Python's text character for character, and so did 6,655 recipes more on three other seeds.

- **Rust port: `music.piece`**, the last generator of the Python package not yet in Rust: the 57 sources, the Viterbi
  harmonisation, the voicings with least voice leading, the composer of day, night and combat pieces and the Standard
  MIDI File writer. The gallery's four pieces come out byte for byte; 2,589 cases of the parts (MIDI files, harmonies,
  voicings and their errors, scores, and every source at six lengths and the edges of its arguments) and 401 random
  recipes (`render_music.txt`, 170 refused) give Python's bytes or message, and so did 4,503 recipes and 1,800 sources
  more on three other seeds. A recipe for a MIDI generator that names a palette, size or scale is refused as in Python.

- **Fixed: `music.piece` passed its `args` to the source unchecked.** A name the source does not take raised a
  TypeError; `m`, `n`, `g` or `turns` of 0 divided by zero; a float where an integer was meant raised a KeyError or a
  TypeError; an eccentricity of 1.5 raised a math domain error; a negative bucket failed an assert; and
  `packard` with 100,000 generations did not finish. Each source now declares its arguments with a kind and a range
  (`sources.ARGS`), and anything else is refused with a ValueError that names the source, the argument and the range.

- **Fixed: the `farey` source ordered tied fractions by the iteration order of a set.** 1/2 and 2/4 compare equal, and
  which came first was CPython's set order, not mathematics. The sequence now holds reduced fractions only, so no two
  are equal.

- **Fixed: `mandel_pi` iterated in complex numbers**, whose multiplication a platform may fuse (FMA) and whose modulus
  is the platform's `hypot`, so the escape count could differ between machines. It iterates in explicit floats now,
  one rounding per operation, with the modulus from `fmath.hypot`.

- **Rust port: `data.enclosures`**, with the `enclosures` reader of `dataio`, on exact fractions. The gallery's six
  certified residues come out with the same pixels; 300 random recipes over twelve files (the gallery's, small balls,
  exponents of ±1000 and numbers of 4000 digits, a ball that contains 0 and one that touches it, 40 rows, labels in
  every character the font has, a ball that misses 0 by exactly one digit, labels and numbers refused) and 150 random
  or damaged files give the same result or message as Python, and so did 3,000 recipes and 9,000 files more on three
  other seeds.

- **Fixed: an enclosure's number read the digits of every script.** The decimal grammar used `\d`, so an Arabic-Indic
  three was read as 3 (and which characters are digits depends on the Unicode version of the Python running it).
  Digits are ASCII now, and the refusal quotes the number with ascii().

- **Fixed: a long exponent reached int() before its length was looked at**, so `1e` followed by thousands of zeros was
  refused with int()'s own message, which Python 3.11 and later word differently from older versions. The length is
  checked first.

- **Fixed: enclosures messages wrote their numbers through float()**, which overflows beyond 1.8e308 (an
  OverflowError instead of the message, for a ball around 1e400 that contains 0) and writes 0 below 5e-324. Numbers
  in messages are now written from the exact fraction, to the same digits as before (`sci`, tested against Python's
  own formatting of floats).

- **Fixed: a claim written with `≥` or `≤` lost a digit in its message**: the message cut two characters off the
  claim, so `≥31` was reported as `|z| >= 1`. The value is kept as written.

- **Fixed: an enclosure label passed the font check through upper()**, which turns the sharp s into SS and the dotless
  i into I: the label was accepted and drawn wider than it was measured. Labels are checked character by character
  now, and a label or claim that names no ball is quoted with ascii().

- **Fixed: an enclosures file was listed whole before its length was looked at.** It is read one line at a time until
  it is known to hold more than 256 balls.

- **Rust port: `data.bounds`**, with the `bounds` reader of `dataio`, on integers of any size. The gallery's table of
  van der Waerden numbers comes out with the same pixels; 300 random recipes over twelve tables (the gallery's, small
  Ramsey numbers, every kind of cell with `≥`, `≤` and spaces, numbers of 300 and 4000 digits, a table that decreases,
  64 columns, labels and cells refused) and 150 random or damaged files give the same result or message as Python, and
  so did 3,000 recipes and 9,000 files more on three other seeds.

- **Fixed: a bounds cell read the digits of every script.** The cell grammar used `\d` and int(), which take Arabic-Indic
  or fullwidth digits, and some only on newer Pythons (U+10D40 and up are digits in Unicode 16, so Python 3.14 read a
  cell that 3.12 refused); the figure then drew them as `?`. Digits are ASCII now, and the refusal quotes the cell with
  ascii().

- **Fixed: a bounds label passed the font check through upper()**, which turns the dotless i into I, the long s into S
  and the sharp s into SS: the label was measured as one character and drawn as two. Labels are checked character by
  character now (ASCII, in the font), and the label, the missing characters and a claim's unknown row or column are
  quoted with ascii(), so a control character no longer reaches the message raw.

- **Fixed: a bounds table was listed whole before its size was looked at**: a 4 MB file of a million short lines took
  350 MB to refuse (a 64 MB one, several GB). The table is read one line at a time until it is known to be too large
  (64 rows or columns), and a line's cells are counted before they are split; 29 MB for the same file.

- **Rust port: `data.circuit_refutation`**, on the LRAT checker of `data.refutation`. The gallery's MOD_3 lower bound
  comes out with the same pixels; 300 random recipes over eight proofs (MOD_3 of the gallery, and three new ones from
  CaDiCaL in tests/data: parity of 3 inputs needs more than 1 gate, parity of 4 more than 2, the majority of 3 more than
  2; a flipped literal, no empty clause, a RAT step, a clause repeating a literal 20,000 times) give the same result or
  message as Python, and so did 1,800 recipes more on three other seeds.

- **Fixed: a short proof stretched over many columns counted each clause once per column** in
  `data.circuit_refutation` too; a slice is counted once now, with the same pixels.

- **Rust port: `data.refutation`**, with the `lrat` reader of `dataio`. The gallery's S(3) = 13 refutation comes out with
  the same pixels; 300 random recipes over eight proofs (the gallery's, W(2;3) = 9 and W(2;4) = 35 from CaDiCaL, a
  flipped literal, no empty clause, a clause repeating a literal 20,000 times, deletions of clauses still needed, a RAT
  step) and 150 random or damaged files give the same result or message as Python, and so did 1,800 recipes and 9,000
  files more on three other seeds.

- **Fixed: nothing bounded the formula of `data.refutation`**, which is built in memory before the proof is read: 1..5000
  in 64 colours with one-term progressions is 1.6 billion clauses. The clauses are counted first and a formula above
  MAX_FORMULA = 4,000,000 is refused by name (the bound `data.circuit_refutation` already had, now shared).

- **Fixed: the LRAT check could take time quadratic in the size of the proof**: a long clause used as a hint by many
  short steps is read in full each time (a 64 MB proof could keep it busy for days). The check stops once it has looked
  at MAX_CHECK_WORK = 500,000,000 literals, each added clause and each hint clause counted in full; real proofs look at
  about 50 per step (tests/test_refutation.py).

- **Fixed: the LRAT reader read numbers with int()**, which takes the digits of other scripts, `+`, and `_` between
  digits, and stopped with int()'s own ValueError on a deletion id of more than 4300 digits. Numbers are ASCII digits
  after an optional minus now, at most 18 of them (leading zeros skipped); a deletion's own id is checked too, and a 0
  inside its list of ids is refused.

- **Fixed: a short proof stretched over many columns counted each clause once per column**; a slice is counted once
  now, with the same pixels.

- **Rust port: `data.circuit`**, with the `circuit` reader of `dataio`. Truth tables are words of 64 inputs. The three
  gallery pictures come out with the same pixels; 300 random recipes over ten circuits (the gallery's MOD_3, the
  majority of 3, parity on 8 and 20 inputs, a dead gate, no gate, random ones on 6 and 10 inputs, one past the new limit)
  and 150 random or damaged files give the same result or message as Python, and so did 1,800 recipes and 9,000 files
  more on three other seeds.

- **Fixed: `data.circuit` built its truth tables one bit at a time**, copying a Python integer of 2^n bits for each bit:
  checking parity on 20 inputs (19 gates) took 88 seconds. The inputs are built by doubling and the function byte by
  byte now (0.2 seconds), with the same tables (tests/test_circuit.py). Drawing the truth row painted a rectangle per
  input, 2^20 of them over each other at n = 20 (160 seconds at 2048 pixels); it paints a rectangle per run of columns of
  one colour now, with the same pixels (9 seconds).

- **Fixed: nothing bounded the memory of the circuit check**, which keeps the truth table of every input and gate:
  100,000 gates on 20 inputs asked for 12.8 GB. A circuit whose (inputs + gates) × 2^n passes MAX_CIRCUIT_BITS = 2^31
  bits (256 MiB) is refused by name.

- **Fixed: an `inputs` count of more than 4300 digits** stopped the circuit reader with int()'s own ValueError instead
  of a reading error; leading zeros are skipped and a longer count is out of range, as any count above 20.

- **Fixed: the messages of `data.circuit` quoted the recipe's function with repr()**; with ascii() now, in Python and
  Rust.

- **Rust port: `data.instances`**, with the `instances` reader of `dataio` (COCO RLE, as run lengths or pycocotools'
  compressed strings, and cells). The two gallery pictures come out with the same pixels; 300 random recipes over eight
  scenes (with and without a prediction, an overlap, an empty mask, no instance at all, IoU of exactly 1/2, 40
  annotations and 36 predictions on 300 × 200) and 160 random or damaged files give the same result or message as
  Python, and so did 1,800 recipes and 9,000 files more on three other seeds. PQ and its comparison with the stated
  value are exact fractions on integers of any size, as in Python.

- **Fixed: the stated PQ of `data.instances` was read with Fraction() and str.isdigit()**, which take the digits of
  other scripts (which ones depends on the Unicode version of the Python running it), `_` between digits, and a sign
  in a fraction. A decimal such as 0.4326 or .5, or a fraction such as 3/7, in ASCII digits, is what is read now
  (tests/test_instances_input.py).

- **Fixed: a compressed RLE string could hold a number of any length**, decoded in time quadratic in its length (300,000
  characters took minutes). pycocotools reads a number into 64 bits; more than 13 characters (65 bits) are refused.

- **Fixed: the RLE `size` of a mask was compared with Python's ==**, so `[true, 3]` and `[2.0, 3]` passed for `[2, 3]`,
  and its message printed any JSON value with repr(). It must be two integers now, and the message says so.

- **Fixed: the messages of `data.instances` quoted the recipe's `expect` and `pq` and the data's `meta` as they are**
  (control characters, bidirectional overrides) or with repr(). They quote them with ascii() now, in Python and Rust.

- **Fixed: the description (alt text) of `data.instances` with `show: prediction` on data without a prediction** raised
  TypeError; it describes the truth now, the set the generator draws.

- **Fixed: a `\uXXXX` escape that ends a JSON text had two messages**: Python 3.12 calls it an invalid escape,
  3.14 an unterminated string. The newer message, on every Python (tests/test_data_port.py). Rust gave the column of
  every invalid escape one character late, and called a backslash at the very end an invalid escape; it says what
  Python says now. Found by the random files of `data.instances`.

- **Fixed: a JSON text with a lone surrogate (`\ud83d` with no low half after it) was read**: json.loads keeps
  it in the string, which cannot be written as UTF-8. Rust, which cannot hold it, refused the file at that point,
  with its own message and before the errors after it that Python reports. Both refuse such a text now, once the
  rest of it is valid, with one message; in recipes and manifests too.

- **Fixed (Rust): the repr of a float exactly halfway between two shortest decimals** (1059438285926254.25) could end in
  the odd digit; Python takes the even one. It matters where a message prints a float, as `expect` does with the
  data's numbers. Checked against Python on 402,037 floats.

- **Rust port: `data.image`**, with the `png` and `ppm` readers of `dataio` and the resampling (nearest, or the exact
  area-weighted mean in linear light), RGB dithering (Bayer, serpentine Floyd–Steinberg) and Sobel outline it uses. The
  three gallery pictures come out with the same pixels, 22 to 29 times faster than Python; 300 random recipes over
  eight pictures (a gradient, every alpha, noise in binary and ASCII PPM, one pixel, a strip, an indexed PNG with a
  transparent colour, hard edges) and 200 random or damaged PNG and PPM files give the same result or message as
  Python; so did 1,800 recipes and 9,000 files more on three other seeds. Floyd–Steinberg asks for the colour rounded
  half to even, as Python's round() does: its errors are sixteenths, so halves happen.

- **Fixed: `Palette.nearest` cached its answer under the colour rounded to 6 decimals.** Two colours closer than that,
  on either side of the line between two palette colours, got the answer of the one asked first, so a pixel of
  `data.image` (whose colours are means and diffused errors, not whole numbers) could depend on the pixels before it.
  The cache is keyed by the exact colour now (tests/test_image_input.py). No gallery picture changed: whole-number
  colours were never affected.

- **Fixed: the numbers of a PGM or PPM file were read with int()**, which refuses more than 4300 digits (or what
  PYTHONINTMAXSTRDIGITS says) with its own ValueError, naming neither the file nor the reason; a sample of an ASCII PPM
  also took a sign, `_` and the digits of other scripts, and `-1` raised the ValueError of bytes(). A number is read as
  Rust reads it (its text without leading zeros, its value saturated at 2^64 − 1), and a PPM sample must be ASCII
  digits, as a PGM sample already had to be.

- **Fixed: an input path or output name could hold control characters**, line and paragraph separators and
  bidirectional overrides (U+202E), which reached every message that names the file, and the name of the written file,
  as they are: a tab, a new line or a right-to-left override in a recipe from someone else could break a log line or
  show another name. They are refused now, from a fixed list (U+0000–U+001F, U+007F–U+009F, U+200E, U+200F,
  U+2028–U+202E, U+2066–U+2069) rather than str.isprintable(), whose answer depends on the Unicode version; in Python
  and in Rust (tests/test_input_path.py; render_names.txt grows to 110 recipes).

- **Fixed: the other messages that quote text from a recipe, a file name or the command line used repr() too**, and
  gave two messages for one recipe as the refused parameter value did: unknown recipe keys, parameters and generators,
  input and output paths, data formats, palette names, ramps and colours, `--out-dir`, `--set`, `--date` and
  `--license`. They quote it with ascii() now, in Python and in Rust (tests/test_ascii_messages.py); 30 recipes with
  such names give the same message in Rust (render_names.txt).

- **Rust port: `data.catalog`**, with the `catalog` reader of `dataio`. The two gallery pictures come out with the same
  pixels, 5 to 7 times faster than Python; 400 random recipes (Conway's still lifes and pseudo still lifes, oscillators
  of period 2, 3 and 15, ships and gliders, the gallery's 49 still lifes under Move, cells kept by S0, rules that grow
  without end, rows of 9 and of 13 blocks) and 90 random or damaged files give the same result or message as Python,
  and so do 240 checks with a budget that runs out at each generation in turn; so did 3,600 recipes, 2,700 checks and
  9,000 files more on three other seeds. A generation is computed on sorted cells instead of a hashed set, with the
  same results.

- **Fixed: simulating a catalogue had no limit.** A pattern may grow without end under some rules and a period may be
  1000: one cell under B1/S012345678 checked as an oscillator of period 1000 asks about 1.3·10^9 cell-generations, and
  Python took 116 s for the first 5·10^7. The simulation now has a budget for the whole catalogue, `MAX_SIM_WORK` =
  2·10^7 cell-generations (a generation of n live cells counts n + 1, taken before it is simulated), about 35 s of
  Python at worst; past it the figure is refused with a message, in Python and in Rust.

- **Fixed: a `WxH:` of more than 4300 digits in a catalogue** raised Python's own ValueError (int() refuses them since
  3.11), naming neither the file nor the line. A declared side is read as the sides of `boards` are, and one past 256
  is refused as too long, as a row is.

- **Fixed: the `shift` of a ship was read with int()**, which takes any Unicode digit, and the Unicode version of the
  Python that runs decides which: `shift` = U+10D41 (a Garay digit, new in Unicode 16) followed by `,1` drew on Python
  3.14 and was refused on 3.12. It is now ASCII digits with an optional sign, as the rule is read; underscores, digits
  of other scripts and tabs are refused, and the refusal quotes the text with ascii().

- **Fixed: a refused parameter value was quoted with repr()**, which escapes a character or prints it as it is
  depending on the Unicode version (U+10D41 escaped by 3.12, printed by 3.14), so one recipe gave two messages. It is
  quoted with ascii() now, in Python and in Rust: `'é'` is written `'\xe9'`.

- **Rust port: `data.pratt`**, with the `pratt` reader of `dataio` and modular powers in the Rust `bigint`. The gallery
  picture comes out with the same pixels, 6 times faster than Python; 300 random recipes and 90 random or damaged files
  give the same result or message as Python, and so do 240 checks with a budget that runs out at each power in turn and
  trees of shared primes past `MAX_TREE`; so did 2,700 recipes, 2,700 checks and trees and 9,000 files more on three
  other seeds. The tree is walked without recursion, in Python's order.

- **Fixed: checking a Pratt certificate had no limit.** Each line takes a modular power per factor of p − 1, a
  4000-digit power alone takes seconds and a line may list hundreds of factors, so a certificate of a 2000-digit prime
  with 631 factors kept Python busy for 8 minutes (474 s); a 4000-digit one would take about two hours by the same
  count. The powers now have a budget for the whole file, 5·10^9 products of 64-bit words (a power with an e-bit
  exponent modulo a w-word number counts e·w², taken before it is computed), about a minute: that file is refused after
  50 s, in Python and in Rust, with a message. The prime a recipe states is quoted with `ascii()` in the refusal, as a
  text parameter may hold a line break.

- **Rust port: `data.rank`**, with the `ecpoints` reader of `dataio`, the addition of points on y² = x³ − n²x in exact
  fractions and the search for witnesses (a sign, or an odd prime modulo which a coordinate is not a square). The
  gallery picture comes out with the same pixels, 7 times faster than Python; 400 random recipes and 90 random or
  damaged files give the same result or message as Python, and so did 4,500 recipes and 9,000 files more on three other
  seeds. Its squarefree check is the one of `data.triangle`, with its limits.

- **Rust port: `data.triangle` and `data.coloring`**, with the `triangles` and `coloring` readers of `dataio` and a Rust
  `rational` (exact fractions, compared by cross-multiplication, written as Python's `Fraction`). The three gallery
  pictures come out with the same pixels, 4 to 7 times faster than Python; 400 random recipes and 180 random or damaged
  files give the same result or message as Python, and so did 4,500 recipes and 9,000 files more on three other seeds.

- **Fixed: the squarefree check of `data.triangle` and `data.rank` had no limit.** It tried every d up to the square
  root of n, so an area of 40 digits would never finish. It now divides only up to the cube root (what is left has at
  most two prime factors, so it has a square factor only if it is a square: the same answers), refuses an n of more
  than 18 digits by name, and stops a file at 10^7 trial divisions in all.

- **Fixed: the progression and sum checks of `data.coloring` had no limit.** A large file of long colourings could
  take hours; a file now stops at 10^8 steps, with a message.

- **Fixed: the fraction reader let "--3" through** to `int()`, whose message named neither the file nor the line (as
  the b-file reader did with "--2"); a number is now an optional `-`, ASCII digits and an optional `/` and digits. A
  colouring line of commas only reached `max()` of nothing, a number of more than 4,300 digits reached `int()`'s own
  limit, and a line of millions of digits was made into a list before its length was checked: all three are refused by
  name now. The colouring `lengths` are read in ASCII digits only, quoted with `ascii()`.

- **Rust port: `data.sequence` and `data.bits`**, with the `bfile` reader of `dataio` and, in the Rust `bigint`,
  Python's `float(int)` and `int / int` correctly rounded (subnormals and overflow included: 613 cases against Python),
  bit lengths and the bits themselves. The two gallery pictures come out with the same pixels, 6 to 7 times faster
  than Python; 400 random recipes and 90 random or damaged b-files give the same result or message as Python, and so
  did 4,500 recipes and 9,000 files more on three other seeds.

- **Fixed: the b-file reader let "--2" through.** Its check stripped every leading minus sign, so `--2` passed and
  `int()` then failed with its own message, which named neither the file nor the line; an integer is now an optional
  `-` and ASCII digits. An index of more than 18 digits is refused by name: one of 5000 digits gave Python's own
  digit-limit message.

- **The integers of a recipe's `terms`, `combs` and `ones` are read in ASCII digits only**, and their messages quote the
  text with `ascii()`: `int()` also reads the digits of every script (`٣,５` was read as `3,5`), and which characters
  are digits depends on the Unicode version of the Python running it.

- **Fixed: a message naming an input file depended on the system.** The data folder and the recipe's path were joined
  with `os.path.join`, which puts a backslash between them on Windows, so the same recipe gave another message there.
  They are joined with `/` on every system now (the recipe's path already admits only `/`), as the Rust port does; its
  fixtures found it on their first run on Windows.

- **Rust port: `data.dependent3d` and `anim.dependent3d`**, with the `boards3d` reader of `dataio`. The gallery picture
  comes out with the same pixels and the turning box as the very same GIF file, 8 to 10 times faster than Python; 300 random recipes and 90
  random or damaged box files give the same result or message as Python, and so did 3,000 recipes and 9,000 files more
  on three other seeds.
- **Fixed: `data.dependent3d` built the repeated boxes before checking that they fit.** `repeat` copied every box r³
  times first: a full 64³ box repeated 4 times at 64×64 took 1.1 GB and 2.4 s before being refused. The fit is now checked on the
  sides alone, before anything is built.
- **Fixed: the cubes to paint had no limit.** 262,144 cubes that fit ran for more than a minute, and the largest boxes
  for hours. The cubes painted times the pixels of one cube picture may now be at most 4 × 10⁷, checked before drawing
  (at that limit Python takes about 20 s); the animation counts every cube of every frame, the layers it builds included.
- **Fixed: `anim.dependent3d` escaped the pixel budget of animations.** Its frame count (turns × layers) comes from the
  file, so the budget was never checked: 1024 frames of 1024×1024 were still being drawn after a minute, at 560 MB and
  growing. Like `anim.frames`, it is now checked as soon as the file is read (`Generator.frames_of`).
- **Fixed: telling boxes apart tried every translation of the torus**, as boards did: a 16³ box took more than a minute.
  Only the translations that bring a point to the origin are tried now (the same result, checked against the old way on
  150 random boxes), and more than 10⁸ steps in all is refused before any comparison, as for boards.
  No picture of the gallery changed.

- **Rust port: `data.dependent`**, with the `boards` reader of `dataio`. The gallery picture comes out with the same
  pixels, 10 times faster than Python; 400 random recipes and 90 random or damaged board files give the same result or
  message as Python, and so did 9,000 recipes and 9,000 files more on three other seeds.
- **Fixed: telling the boards of `data.dependent` apart took hours.** `distinct` (on by default) tried every
  translation of the torus for every symmetry, a cost of about side⁴ per board: a 48×48 board took 5 s and the largest
  allowed, 256×256, hours. Only the translations that bring a point to (0, 0) can give the smallest image, so only those
  are tried now (the same result, checked against the old way on 400 random boards), and more than 10⁸ steps in all is
  refused before any comparison: at that limit Python takes about 23 s.
- **Fixed: a board or box side of more than 4300 digits raised `int()`'s own error**, whose message (and whether it is
  raised at all) depends on the Python version; such a side is now read as what it is, too long, and leading zeros
  are read as before.
- **Messages quote text taken from a file with `ascii()`**, as the number readers already did, in the board, box,
  catalogue, triangle, Pratt, circuit, bounds and instance readers. `repr()` prints or escapes a character according to
  the Unicode version of the Python running it, so a character assigned in a recent Unicode could give a different
  message on another Python; `ascii()` escapes everything outside ASCII, the same everywhere.

- **Rust port: `anim.epicycles` and `anim.frames`.** The discrete Fourier transform drawn as rotating circles, and
  sequences of grids computed elsewhere (by a Lean program, for instance), with the `frames` reader of `dataio`. The
  three animations of the gallery come out as the very same GIF files, 8 to 11 times faster than Python; 120 more
  random recipes and 90 random or damaged sequence files give the same result or message as Python, and so did 16,500
  recipes and 9,000 files more on three other seeds.
- **Fixed: `anim.frames` drew every frame before checking the pixel budget.** It has no `frames` parameter (the count
  is the file's), so the budget was checked only after drawing: 1000 frames of 1024×1024 took gigabytes before being
  refused. It is now checked as soon as the file is read. No picture of the gallery changed.

- **Rust port: `anim.life`, `anim.wave`, `anim.lorenz` and `anim.diffuse`.** Life-like automata, the wave equation, the
  Lorenz attractor and the heat equation on a data grid, with the budgets of animations and simulations and the choice
  of container from `output`. The six animations of the gallery come out as the very same GIF files, 8 to 28 times
  faster than Python; 264 random recipes (a third of them over a budget, with a bad rule, pattern, delay, palette or
  `output`) give the same frames, file or message, and so did 11,100 more on three other seeds.
- **Fixed: animations that filled the memory, ran for hours or crashed.** Found by the port:
  - `anim.lorenz`: when `dt` is too large for `sigma` (σ·dt beyond about 2.8) Runge–Kutta blows up, and the trail drew
    a line towards 10³⁰⁰: 8 GB in ten seconds. An orbit that leaves |x|, |y|, |z| ≤ 10⁶ is now refused, with the step
    where it does; the trail is drawn with the clipped line of `draw.annotate` (the same pixels, at most the canvas per
    segment); and 1000 frames of a 100,000-step trail (5·10⁷ segments, hours) are refused before any work, above
    2·10⁷ segments;
  - `anim.life`: a pattern larger than the board crashed with IndexError; it is now refused. The rule `B3/S23` followed
    by a newline was accepted (`re.match` with `$`);
  - `anim.wave`: a board narrower than 2 cells, or two sources further apart than the board is high, crashed with
    IndexError; boards smaller than 8×8 and sources off the board are now refused;
  - `output`: a number or a list raised TypeError (0 or [] passed as no output), and the extension was read with the
    system's rules (a backslash separates folders on Windows only); it must now be a file name, read the same way
    everywhere.
  No picture of the gallery changed.

- **Rust port: GIF and APNG (`anim`).** The writers and readers of animations, LZW included, with the hash of their
  frames. 300 random animations (1 to 256 colours, transparency, frames that fill the LZW table, a sixth with a defect)
  give the GIF bytes of Python and the same frames through APNG, and 1,227 files (written by exactfig or built with what
  it never writes: frame rectangles, local colour tables, every disposal, partial alpha, every row filter, random LZW
  streams) give the same frames or the same message, cut, flipped or patched included; so did 4,500 more animations and
  18,321 more files on three other seeds.
- **Fixed: animations that hung the reader, were read half, or were written corrupt.** Found by the port:
  - a GIF's LZW minimum code size of n built a table of 2ⁿ entries: 255 never finished. It is now 2 to 8, as the format
    says;
  - a GIF cut inside its colour table was read as an animation of no frames; a GIF or APNG cut short or damaged raised
    `struct.error` or `zlib.error`, whose words change with the Python version, and the APNG checksums were not read.
    Each case now says where the file ends or which chunk is wrong;
  - a chunk type damaged into a newline or any other byte went into the message as it was; it is now written in hex
    (in the PNG reader too);
  - the writers wrote a corrupt GIF for a colour index outside the palette or a frame with too few pixels, raised
    `struct.error` for a delay or a size the format cannot hold, and `bytes must be in range(0, 256)` for an APNG
    index of 300. Each is now refused with a message.
  No picture of the gallery changed.

- **Rust port: `draw.annotate` and `compose`.** Annotations (lines, polylines, polygons, rectangles, circles, markers,
  arrows, text in the 3×5 font and scale bars, in pixels or unit coordinates) and figures of up to 16 layers of any
  ported image generator, data included, stacked over, under or as a mask. 320 random recipes (shapes on, across and far
  off the canvas, one to four layers, a third with a defect) give the same pixels or the same message as Python, and so
  did 19,200 more on three other seeds. The two figures of the gallery give the pixels of the manifest, 15 to 20 times
  faster than Python.
- **Fixed: annotations that ran for hours, and recipes that crashed or were half read.** Found by the port:
  - one shape could take hours or all the memory: the schema allows coordinates of 10⁴, multiplied by the size in unit
    coordinates, and a filled disc, rectangle or polygon, a circle, a line or a large text listed every one of its
    points (up to 10¹⁴) before the canvas clipped them. Each primitive now computes only the part on the canvas, with
    the same pixels: Bresenham's lines and the midpoint circle by their closed forms, checked against the loops they
    replace (every circle up to radius 1,500 in the tests, and radii up to 2·10⁷), so a shape costs at most the canvas;
  - a layer was drawn at the figure's size even past its own generator's limit (a 2048×2048 cave tile where `forge.*`
    stops at 512); it is now refused;
  - an `input` given to `compose` itself was ignored without a word; it is now refused;
  - TypeError instead of a message for a generator name, a shape type or `params` that is not a string or an object (a
    list is unhashable, a number is not iterable), and a `params` string was read as a list of parameter names;
  - `ı` and `ſ` were accepted in annotation text because they upper-case to `I` and `S`; text is ASCII, as everywhere.
  No picture of the gallery changed.

- **Rust port: `data.field` and `data.scatter`, with the data readers.** `dataio` reads grids and point sets from CSV,
  PGM (P2 and P5), NPY (formats 1 to 3) and JSON to the same doubles as Python and refuses what Python refuses, with the
  same message; `scatter` triangulates with exact predicates (a floating-point filter first, big integers when it cannot
  decide, as Python's exact arithmetic does) and reconstructs linearly or by the nearest sample. Recipes pin their input
  file by SHA-256 and render from a base folder (`--base DIR` in the example). 720 random or damaged data files (UTF-8
  with and without a BOM, UTF-16, odd spaces and line ends, bytes changed, inserted or cut) and 140 data recipes give
  the same values, pixels or message as Python, and so did 64,800 more files and 8,400 more recipes on three other
  seeds. The five data assets of the gallery give the pixels of the manifest; Rust renders them 10 to 40 times faster,
  process start included.
- **Fixed: damaged data files crashed the readers, or were read differently by different Pythons.** Found by the port;
  each case is now refused with a message, the same on every Python:
  - numbers in other scripts: `float()` reads the decimal digits of every script, and which characters are digits
    depends on the Unicode version (U+16D71 is refused by 3.12 and read as 1 by 3.14). Numbers are now ASCII;
  - JSON nested more than 64 deep (RecursionError on 3.12, accepted on 3.14), an integer of more than 4,000 digits
    (ValueError from `int()` on 3.11 and later), an integer beyond the largest double (OverflowError), and `x`, `y` or
    `value` columns that are not lists (TypeError). Recipes and manifests now go through the same `parse_json`, with
    the same limits;
  - a trailing comma in JSON was "Expecting value" at the bracket on 3.12 and "Illegal trailing comma before end of
    array" at the comma from 3.13: the newer message everywhere;
  - the byte named in a UTF-8 error was counted from the end of the BOM, not from the start of the file;
  - a PGM sample that is not digits (ValueError; a sign was taken, so `-1` became a negative sample);
  - NPY: a file shorter than its header (IndexError, struct.error), a header that is not text (UnicodeDecodeError),
    headers that `ast.literal_eval` refused with TypeError or RecursionError, a dtype size such as `'<f²'` (`isdigit()`
    accepts it, `int()` does not) and a `fortran_order` that is not a bool (any true value was taken). The header is
    now read by a small grammar instead of `ast.literal_eval`;
  - contour levels with an interval so small that the first one overflowed (`int(inf)`, OverflowError);
  - scattered samples whose span cannot be divided into the pixels (ZeroDivisionError, or a NaN that `fmath` then
    refused), and shading where the pixel size rounds to 0 (ZeroDivisionError). Where the slope is not a number (an
    overflowing gradient), the pixel is now left unshaded instead of raising from `cos(nan)`;
  - a recipe whose input file is missing and whose hash had to be computed (FileNotFoundError); and an input `sha256`
    followed by a newline was accepted.
  No picture of the gallery changed.

- **Rust port: `math.sandpile`, with exact big integers.** `bigint` gives what Python's `int` gives for +, −, ×,
  floor division and `str()` (Knuth's long division, no dependencies), checked on 2,000 random operations up to 300
  digits, among them the edges of long division, and on the order of the sandpile group for n = 1..14 (a number of
  103 digits for n = 14). The order a recipe states is read with Python's `int()` rules and compared exactly, and the
  message of a wrong order is the same, digit for digit. The identity of the 160 × 160 group takes 3.3 s in Rust and
  55.6 s in Python. The random recipes are now 680.

- **Fixed: a `pair` parameter accepted `null` everywhere, and five generators crashed on it.** `math.logistic` (`r`,
  `x`), `math.domain` (`centre`) and `anim.lorenz` (`start`) unpacked it and raised TypeError. `null` is now accepted
  only where it is the default and means something (the `c` of `forge.fractal.julia`, the `range` of the data
  generators); elsewhere it is refused with the usual message.
- **Fixed: `math.logistic` with an empty or inverted `x` range.** `[a, a]` divided 0 by 0 as soon as the orbit hit `a`
  (with `x0` = 0 it always does); `[b, a]` with b > a drew an empty picture without a word. The range must now go up.
- **Fixed: `math.fourier` on a canvas 1 px wide** divided by `w − 1`; it now draws x = −π there.
- **Fixed: `math.domain` refused natural views of `exp(1/z)`.** Near the essential singularity |f|² overflows to
  infinity while f itself is finite, and `log2` refused it ("log of inf"): zooming on 0 with a span of 0.1 failed. The
  phase is drawn as before and the iso-lines of the modulus skip those pixels. No gallery picture changed.
- **Rust port: the pictures of classical mathematics.** `math.domain`, `math.logistic`, `math.ulam`, `math.modmult` and
  `math.fourier`, with the marching-squares contours of `data.field` and Python's `int()` for the `orders` text (spaces,
  a sign, underscores between digits; `\x1c` is not a space there, though `str.strip()` would remove it). Their 8
  gallery assets give the pixels of the manifest; the random recipes are now 620 (300 of them for these generators,
  refused ones included) and all give the same pixels or message as Python. `cargo run --release --example render --
  recipe.json out.png` renders one recipe. On the gallery Rust is 3 to 50 times faster than Python, process start
  included; a 1024×1024 `exp(1/z)` takes 0.25 s against 24.6 s, and a 2048×600 Fourier figure 0.18 s against 5.6 s.

- **Fixed: sums of floats no longer depend on the Python version.** From Python 3.12 the built-in `sum()` of floats is
  compensated (Neumaier), so `sum([0.1] * 10)` is 1.0 there and 0.9999999999999999 on 3.10 and 3.11, both of which
  exactfig supports. The sums that reach an output now go through the new `fmath.total`, the 3.12 algorithm written
  out: the weights of `Rng.weighted`, the colour half of `canvas.distance` (the variety gate of the critters, which also
  summed in the order of a Python set and now goes in index order), and the float sums of the music sources and of
  `composer.pick`. `fmath.total` equals `sum()` on 3.12 and 3.14 on 400,000 random lists (infinities, −0.0 and overflow
  included). No asset of the gallery changed, and the gallery also reproduced on a Python without the compensated
  `sum()` before the change: the risk was latent. Found by the Rust port, which needs one definition to copy.
- **Fixed: `fmath.pow` with the exponent 0.5** now follows the rules it states for every other exponent: a negative base,
  −inf included, raises "is not real" (it raised the generic `math domain error` of `math.sqrt`), and `pow(-0.0, 0.5)`
  is +0 as C99 Annex F says (it was −0.0). Found by the Rust port. No picture changed; the gallery was recorded again
  because `fmath.py` is part of every generator's code hash.
- **Rust port:** `sha256` (FIPS 180-4, no dependencies) and `rng` (xorshift32 seeded by SHA-256), identical to
  Python's `hashlib` and `exactfig.rng` on 1,102 cases, stream for stream.
- **Rust port:** `png`, with its own deflate and inflate and no dependencies. Every gallery PNG decodes to the pixels the
  manifest recorded, and 311 files that exactfig never writes (every colour type, every row filter, files cut short,
  flipped bits with the chunk checksum made right again, missing or short palettes) give the same pixels or the same error
  message as `exactfig.pixel.png.decode`. The inflater behaves as Python's `zlib.decompressobj`: a stream cut short gives
  what it holds, so the error names the wrong length, and a stream that ends checks its Adler-32.
- **Rust port:** `palette`: OKLab both ways to the bit, the builders of `mf32`, `mono4` and `sci` give the frozen hex,
  and the nearest colour gives the same index (2,320 cases).
- **Rust port:** `pxmath` and `canvas`, identical to Python on 4,203 cases: every noise, Worley, the automata, the
  fractals, the Bézier curves, Vogel, Bresenham, the midpoint circle, the signed distances, Poisson disc, Floyd–Steinberg
  and Atkinson, and 120 random drawings (every primitive, shading by light, outline, paste, scaling) compared by the hash
  of their pixels and of the point sets they return, with the signature and the distance of the critters' variety gate.
  Point sets are ordered sets, so what Python paints "in sorted order" is painted in the same order.
- **Fixed: a tiny `forge.flora.tree` recipe could exhaust the memory.** On a canvas narrower than the padding of the
  crown (`w < 2 * (leaf_size + 2)`, e.g. 7×17 with the default leaves) the scale of the tree was negative, so the tree was
  drawn mirrored; with a straight trunk (`sway` 0, a horizontal span of 0 divided by 1e-9) it was about −3·10⁹, and one
  branch became a Bresenham line of billions of points until the process was killed. The scale is now never below 0:
  such a canvas gets a point of trunk with its leaves. Found by random recipes for the Rust port.
- **Fixed: `forge.sky.gradient` with a `star_gap` below one pixel** asked for more stars than pixels, and the work grows
  as area / gap²: 0.1 on 64×32 ran for more than 20 s, 0.01 on 512×512 would not end. `star_gap` is now 0 (no stars) or
  at least 1, and a smaller value is refused with a message saying so. No recipe of the gallery is affected.
- **Fixed: values the schemas accept raised IndexError or ZeroDivisionError.** `forge.tile.cave` with a one-tone ramp
  (`ink`, `bone`) for the walls or the floor, and `forge.tile.terrain` with a palette of the recipe whose ramps are shorter
  than the tones it uses, now take the last tone of the ramp; `forge.sky.gradient` with `star_band` 0 drew nothing and
  raised; `forge.flora.tree` with `leaf_size` 0 divided by zero; error diffusion (`floyd`, `atkinson`) onto a one-colour
  ramp divided by zero, in `forge.sky.gradient` and in `data.field`. `poisson_disc` now refuses a distance that is not
  positive and returns no points on an empty area. Found while porting to Rust; none of these inputs rendered before, so
  no picture that did render changes.
- **Fixed: `forge.flora.tree` painted in the order of a Python set.** Thick branches paint the pixel to the right of each
  point of the line, and that pixel may be on the line too, so the order decided which tone stayed: it was the iteration
  order of a set of tuples, which is CPython's and not a rule. The points now go in sorted order. 14 of 300 random trees
  change; the trees of the gallery do not. The generator's version is now 2.
- **Rust port: the first generators, from recipe to PNG.** `json` (the values `json.loads` gives, NaN and ±Infinity
  included, key order kept), `dither`, `registry` (closed schemas with Python's messages, word for word), `render`
  (normal form, palette of the recipe, size and scale checks, draw, scale, content hash, PNG) and eight generators:
  `forge.tile.stone`, `forge.tile.terrain`, `forge.tile.cave`, `forge.sprite.critters`, `forge.icon.gem`,
  `forge.flora.tree`, `forge.sky.gradient` and `forge.fractal.julia`. The 15 gallery assets they draw give the pixels of
  the manifest, and 320 random recipes (80 of them invalid on purpose: values out of range, wrong types, unknown keys, bad
  sizes, scales, seeds and palettes, palettes without the ramp) give the same pixels or the same error message as Python.
  The PNG bytes are not Python's (Python compresses with the system's zlib, Rust with its own deflate), which is why
  `verify` compares pixels; they decode back to the same pixels.
- The gallery was recorded again: every generator's code hash changed and the trees are version 2. No pixel changed, and
  `verify --strict` reproduces all 68 assets.
- CI: the Rust job also runs `cargo fmt --check` and `cargo clippy -D warnings` (on Linux), with a `rustfmt.toml` of
  width 120, the line length of the Python code.

## 0.18.0 (2026-12-04)

- **New generator `data.rank`: lower bounds for the rank of the congruent-number curves, checked first.** The new format
  `ecpoints` gives one curve y² = x³ − n²x per line, `n x1 y1 x2 y2 …` in exact fractions. Before drawing, exactfig checks
  that every point is on the curve with y ≠ 0, and that every sum of a non-empty choice of the points and one of the four
  torsion points has a coordinate among x, x − n, x + n that is not a square, with its witness (a sign, or a prime by
  Euler's criterion): no such sum is twice a point, so the k points are independent modulo 2E(Q) and the torsion, and
  the rank is at least k. Each curve is drawn as a table of the sums and their witnesses. Tests: rank ≥ 1 for 5 and 6, the
  points of the Lean theorems for 1254 and 2774, four ways of being dependent refused (a double, a translate by (0, 0),
  an opposite, and a third point P1 + P2 on n = 34), and the refusals of the reader.
- **New generators `data.dependent3d` and `anim.dependent3d`: the same check in three dimensions, drawn in isometric
  view.** The format `boards3d` gives one box per line, `WxHxD: layer | layer | …`, from the bottom layer up. Before
  drawing, exactfig refuses a point with more than `k` of its 26 neighbours (3D kings graph) on the torus or in the box,
  a wrong `population` or `count`, and two boxes equal up to the symmetries of the box (the axis permutations that keep
  its sides with the 8 reflections, 48 for a cube, and the translations of the torus). Each point is a unit cube drawn
  with integer inequalities only and painted in increasing x + y + z; `explode` lifts the layers apart, because in
  isometric view (x, y, z) and (x + 1, y + 1, z + 1) fall on the same place; `repeat` draws several periods.
  `anim.dependent3d` turns one box by quarter turns, building it layer by layer. Tests: the 26 neighbours on a full
  torus, 7 at a block's corner, 3n + 2 for the product of a plane set with a line (n counted by `data.dependent`), the
  48 images of a chiral set, the even lattice as a maximal 0-dependent set of the 4×4×4 torus, a hidden cube changing no
  pixel, and every pixel compared with an exact ray cast in fractions.
- **Gallery:** rank ≥ 2 for n = 34 and 41 and rank ≥ 3 for n = 1254, with points found by `examples/data/make_data.py`;
  the even lattice of the 4×4×4 torus in three dimensions, as a picture and turning.
- **The Rust port begins** (`rust/`, in this repository, until exactfig is Rust only). First module: `fmath`, which
  reproduces the Python one on 7,124 cases written by the Python package as bit patterns, checked in CI on the three
  systems. The port already found where `fmath.pow` departs from its own documentation for the exponent 0.5: a
  negative base raises the generic `math domain error`, and `pow(-0.0, 0.5)` is −0.0 where C99 says +0; to be fixed
  in both languages together.
- The gallery was recorded again: the generators that read data hash the data readers, which changed; no picture changed.

## 0.17.0 (2026-11-27)

- **New generator `data.dependent`: sets of cells in which every point has at most k neighbours, checked first.** A search
  for the largest k-dependent sets of the kings graph (each point has at most k of its 8 neighbours in the set; OEIS
  A101201 for k = 4 on the n×n torus) writes the sets it found. The new format `boards` gives one board per line with its
  size, `WxH: row row …`, empty rows and columns included: on a torus the empty border is part of the period, and
  `data.catalog` trims it. Before drawing, exactfig refuses a point with more than `k` neighbours, on the torus (rows and
  columns wrap around; on a side of 1 or 2 a neighbour may be the same cell several times, as in A101201) or on the board
  (`topology`), a board whose number of points is not the stated one (`population`, or `populations` for a list in file
  order), the wrong number of boards (`count`), and two boards that are the same up to the symmetries of the board, the
  translations of the torus included (`distinct`). Each board is drawn whole, with a frame.
- **Gallery:** sets with a(n) points for n = 3 to 10, the published terms of A101201. Tests: a(1) = 0 and a(2) = 2 (a
  cell of a small torus is its own neighbour), the periodic set {(x, y) : 2x + y mod 5 in {0, 1, 2}} with exactly 4
  neighbours at every point, a set that is 4-dependent on the board but not on the torus, translates and mirror images
  refused as repeats, every refusal of the reader.
- The gallery was recorded again: the generators that read data hash the data readers, which changed; no picture changed.

## 0.16.0 (2026-11-24)

- **New generator `data.bits`: exact integers in binary, their ones checked.** The terms of an OEIS b-file are drawn one per
  row, each bit at its place value with the units on the right. The recipe states where the ones are (`combs`,
  `n:start,step,count; …`) and how many there are (`ones`), and exactfig refuses to draw a term whose ones are anywhere
  else, a drawn term without its comb (`complete`), or a term that is not positive. Rows have their own width (`each`) or
  one scale (`common`).
- **Gallery:** the partial quotients a(2) to a(8) of OEIS A402278, whose ones come at equal steps by Adams and Davison
  (1977). Tests: the positions by repeated division, the combs recomputed from the closed form with the convergents to
  log2 3 found by comparing powers of 2 and 3, the marks of the picture counted, every refusal; six new misuse cases.

## 0.15.0 (2026-11-23)

- **New generator `data.enclosures`: certified enclosures, checked exactly.** A computer-assisted proof often knows a
  number only inside a ball |z − c| ≤ r (a Krawczyk test, a validated quadrature) and needs only that the ball misses 0.
  The new format `enclosures` gives one ball per line (`label, re, im, radius`, exact decimals read as fractions, never
  rounded; exponents beyond ±1000 and numbers of more than 4000 digits are refused). Before drawing, exactfig refuses a
  ball that contains 0, a ball that misses 0 by fewer than `min_digits` digits, a bound on |z| that a caption quotes
  (`claims`) and that some value in the ball breaks, and a ball that is not within a tolerance of a published value
  (`agrees`). The figure draws each ball as a bar on a log10 axis from its radius to the distance of its centre from 0,
  with the number of digits it misses 0 by.
- **Gallery:** the residue functionals of six families of curves from two unrefereed preprints on the Hodge conjecture
  for Fermat varieties (Peterson, degree 35; Bhattacharjee, degrees 44, 51 and 52), recomputed independently with
  interval arithmetic, with the lower bounds and published values they are quoted with. Tests: decimals read exactly,
  the digits by brute force, the gallery against the papers recomputed with the decimal module, every refusal; five new
  misuse cases.

## 0.14.2 (2026-11-23)

Quality release, driven by a line-coverage run (the test suite and the misuse bench in one process: 91.8 % of the
package's lines) and by fuzzing.

- **Fixed: `fmath.pow` with a negative integer exponent and a zero (or underflowing) power** raised ZeroDivisionError
  (`pow(0.0, -1)`, `pow(1e-200, -2)`); it now returns ±inf, as C99 Annex F says and as the non-integer branch already
  did. New test of the special values of `atan`, `atan2`, `exp` and `pow` (NaN, infinities, signed zeros, overflow,
  underflow), which failed before the fix.
- **Removed dead code:** six `Canvas` methods carried over from the first port (`star`, `mirror_x`, `mirror_y`,
  `radial`, `clean_orphans`, `ascii`) that no generator and no test used. `polygon` now documents that the polygon is
  closed (a pixel whose centre lies on an edge is filled).
- **New tests:** `Canvas.polygon` and `ellipse` against cell counts computed independently (a square, a right triangle
  with its hypotenuse, a concave L); `verify` refusing a broken palette lock (a foreign colour, a semi-transparent pixel)
  and an unreadable animation, and its JSON report; the commands `list`, `palettes`, `alt`, `cvd`, `edit` and `palette`
  when they succeed; the readers refusing malformed PGM, PPM, NPY and JSON files, and reading a .npy file of format
  2.0 written byte by byte from the NumPy specification. Fuzzing `data.bounds` with 4000 random tables raised nothing
  but the intended refusals. No output changes; the gallery is recorded again for the new code hashes.

## 0.14.1 (2026-11-23)

- **Security: animations from outside are read defensively.** Found by fuzzing the decoders (random mutations of the
  gallery's files). The GIF reader allocated the canvas its header declared before checking anything (65535 × 65535
  pixels: 17 GB), and neither the GIF nor the APNG reader checked that a frame lies inside the canvas, that a colour
  table exists and covers the indices used, or that the data is not truncated; the APNG reader inflated frame data
  without a limit (a "zip bomb" of a few kilobytes could inflate to gigabytes). `verify` reads files it did not write,
  so a crafted GIF or APNG could exhaust the memory of the machine checking it. Now the readers refuse, with a
  ValueError and before allocating, a canvas or a total (canvas × frames) above the renderer's own cap of 64 million
  pixels, more than 1000 frames, a frame outside the canvas, a missing or short colour table, data that inflates past
  its frame and any truncated structure; and `verify` decodes PNG and animations with the size the manifest recorded as
  the limit. No output changes; generator code hashes do, so the gallery is recorded again. Tests: a 65535 × 65535 GIF
  refused in under a second, a frame outside the canvas, a GIF without colour table, every truncation of a GIF and an
  APNG, an APNG zip bomb and a huge APNG canvas, the caller's limit, and the decoder's cap equal to the renderer's.

## 0.14.0 (2026-11-22)

- **`data.bounds`: tables of exact values and bounds, checked.** A new data format (`bounds`: labelled rows of cells,
  each an integer, a bound `>n`, `>=n`, `<n`, `<=n`, a range `a..b`, `?` or `-`) and a generator that refuses to draw
  a table whose ranges are empty, whose numbers of exact cells and bounds differ from the recipe's, whose values
  decrease where `monotone` says they cannot, that is not symmetric when `symmetric` says it is, or whose cells differ
  from the ones the recipe quotes (`claims`). Cells are coloured by kind (Okabe–Ito) and carry their value in the 3×5
  font; a legend names the kinds present; the alternative text says what was checked. Gallery: the known van der Waerden
  numbers W(r, k), 7 exact and 13 lower bounds, with their sources in the data file. Tested: the cell grammar by
  membership, W(2, 3) = 9 by brute force, a symmetric table of small Ramsey numbers and the same table spoiled, every
  refusal, and five new misuse cases. The gallery SVG's embedded code hash changes with the data reader; no other output
  changes.

## 0.13.0 (2026-11-22)

- **SVG output, with the provenance inside.** An image recipe whose `output` ends in `.svg` is written as SVG: the same
  pixels as the PNG (one `<path>` of merged rectangles per colour, `crispEdges`, the scale in the `viewBox`), so it
  decodes to exactly the PNG's RGBA and `content_sha256`; the exact alternative text as `<title>` and `<desc>`; and in
  `<metadata>` (`exactfig.svg/1`) the normal-form recipe and its SHA-256, the generator identity, the exactfig version,
  every input's SHA-256 and the content hash. `verify` decodes it with a strict reader that accepts only what exactfig
  writes and refuses an SVG whose embedded provenance is not the manifest's; `exactfig cvd` and `exactfig crate`
  read SVG too (`image/svg+xml`). Gallery: `mod3-circuit.svg`. Tested: the same pixels as the PNG for five gallery
  recipes (data, fractal, transparency, scale > 1), well-formed XML, record and `verify --strict`, and refusal of a
  changed colour, a changed recipe hash, an added element, overlapping and out-of-bounds rectangles.

## 0.12.0 (2026-11-22)

- **Ramp `cat`** in the `sci` palette: the seven categorical colours of Okabe and Ito (2008), without black, added at
  the end so that no earlier index changes; every pair stays at least 0.076 apart (OKLab) for normal vision,
  protanopia, deuteranopia and tritanopia (`exactfig cvd`). For colours that carry different meanings. The ramp `all`
  keeps the 46 colours it had, so image conversions (`data.image`) give the same pixels as before; the other images
  change only their PNG palette table (53 entries), not their pixels.
- **`data.circuit` version 2**: gates are coloured by the operations the circuit uses (in the order of their truth
  tables, evenly round the ramp), so two operations never share a colour while the ramp has enough; the 0 cells of the
  truth row, the wires and the inputs are drawn in greys that stay clear of the background and of `cat`.
- Gallery: the van der Waerden witness, the instance masks and both circuits now use `cat`; none of their colour pairs
  falls below 0.06 for any vision, and a test keeps it so.
- Correction to 0.11.0's notes: the close pair in the circuit figures was the truth row's 0 cells against the
  background, not two gate colours.

## 0.11.0 (2026-11-22)

- **`exactfig cvd`**: a colour-blindness audit of every recorded image. It simulates protanopia, deuteranopia and
  tritanopia (Machado, Oliveira and Fernandes 2009, severity 1, linear sRGB; `pixel/cvd.py`, pure) on the colours each
  image actually uses (`--share`, default 0.5 % of the opaque pixels) and reports, per vision, the closest pair in OKLab
  and the pairs below `--min` (default 0.06); `--json` for a machine report. It informs and changes nothing. Tested
  against facts that do not depend on exactfig: every row of the three matrices sums to 1 (greys unchanged), red and
  green come together for protanopes and deuteranopes but not for tritanopes, blue and yellow stay apart.
  On this gallery it finds the van der Waerden witness (two colours at 0.017 for deuteranopes), the instance masks and
  the circuits' gate colours worth revisiting.

## 0.10.0 (2026-11-22)

- **Alternative text, exact.** Every recorded file now carries an `alt` text in the manifest (schema: `alt`, at most
  1000 characters), written by `forge/describe.py` after the generator has drawn, and so after its data passed their
  checks: the checked generators state the checked numbers (a circuit's gates, inputs, depth, function and how many
  inputs give 1; a refutation's claim, the size it proves and its clauses; TP, FP, FN and the exact PQ; the patterns,
  cells and rule of a catalogue; the prime and lines of a Pratt certificate; …), the others their own summary, name and
  size. `exactfig alt` lists the texts (`--json`); `verify` warns, and fails with `--strict`, when the text differs
  from the recorded one; `exactfig crate` uses it as each file's description. No pixel changes. Tested against
  independent facts (2^127 − 1 and its 19 lines, 1 on C(5,1) + C(5,4) = 10 of 32 inputs, clause counts read from the
  proof files, the README's exact PQ).

## 0.9.0 (2026-11-22)

- **`exactfig crate`**: writes `ro-crate-metadata.json` beside a manifest, so a gallery folder becomes an RO-Crate 1.3
  in the Process Run Crate 0.6 profile (provenance aligned with W3C PROV), the packaging WorkflowHub reads and Zenodo
  can archive: each file and input with its size and SHA-256, each recorded file as a `CreateAction` with its generator
  (name, version, source hash) as instrument, its inputs and recipe parameters as object, the file as result and
  `--author` (a name or an ORCID URL) as agent. Every file is read first and must match the manifest, so a missing or
  changed file is refused. Deterministic for given files, date, licence, author and name; warns without `--license`.
  Tested against every applicable MUST rule of both specifications and the SHOULD rules it can meet; not given: run
  times, which the manifest does not record.
- Documentation: the architecture trees, `docs/MANIFEST.md` (all 14 input formats, exit codes), CONTRIBUTING (where the
  gallery's data come from), SECURITY.md and the Spanish README (gallery of checked figures, anchors) brought in line
  with the code.

## 0.8.0 (2026-11-22)

- **`data.circuit_refutation`**: the other half of a circuit size. An LRAT proof that no circuit of s two-input gates
  computes a function (so its size is at least s + 1) is checked by reverse unit propagation against a formula exactfig
  writes itself from the claim (`function`, `inputs`, `gates`): a choice of two earlier nodes, an operation of the 16
  and a value on every input row for each gate, the last gate equal to the function. A smaller circuit pads to s gates
  with gates that copy an argument, so the formula is satisfiable exactly when the size is at most s. Drawn as the
  gates against proof order. Gallery: MOD_3 with residue 1 on 3 inputs, a 4-gate circuit and the CaDiCaL proof that 3
  gates do not suffice (677 clauses), whose SHA-256 the circuit's recipe names: the size is exactly 4. Tested against
  a DPLL solver and a brute-force enumeration of circuits on every function of 2 inputs and several of 3: the formula
  is satisfiable exactly when a circuit of that size exists, and a solution reads back as a working circuit.

## 0.7.0 (2026-11-22)

- **`data.circuit`**: a Boolean circuit of two-input gates (a straight-line program), drawn by depth with its value on
  every input along the bottom, only after it is evaluated on all 2^n inputs (bit-parallel, exact) and found equal to
  the stated function: `mod M R`, `threshold K`, `parity` or a hexadecimal truth table. `inputs` and `gates` pin the
  size; `strict` (default) refuses gates that do not lead to the output, so `gates` is the size of the circuit; the
  recipe can name a proof that no smaller circuit exists by its SHA-256 (`proof_sha256`, recorded, not checked). New
  input format `circuit`. Gallery: a 9-gate circuit for MOD_3 with residue 1 on 5 inputs, the smallest size (Knuth,
  TAOCP 7.1.2). Tested on all 16 two-input functions, against a direct count of ones for every target up to 6 inputs,
  and with textbook circuits (the XOR chain is parity, four gates make the majority of 3).

## 0.6.0 (2026-11-16)

- **`data.pratt`**: a Pratt certificate of primality drawn as a tree, only after every line is checked in exact integer
  arithmetic: p − 1 is the product of the stated factors, the witness g has order exactly p − 1 (g^(p−1) ≡ 1 and
  g^((p−1)/q) ≢ 1 for each q), each factor above 2 has its own line, and no line is unused. A composite number has no
  certificate, so none can be drawn (tested for every witness of every composite below 700, Carmichael 561 included).
  New input format `pratt`. Gallery: the 19-line certificate of 2^127 − 1, the prime Lucas proved by hand in 1876.
- **`data.refutation`**: the "no" half of a SAT answer. An LRAT proof that 1..n cannot be coloured (van der Waerden,
  Schur, weak Schur) is checked by reverse unit propagation against a formula exactfig writes itself from the recipe,
  so a proof of another claim does not check; RAT steps are refused; it must reach the empty clause. Drawn as the
  numbers against proof order. New input format `lrat` (textual). Gallery: the proof that 1..14 has no 3-colouring
  without x + y in a colour, beside the witness for 13, whose recipe now names the proof by its SHA-256: S(3) = 13.
  Tested against W(2;3) = 9 and W(2;4) = 35 (CaDiCaL proofs, also accepted by cake_lpr) and against `data.coloring`'s
  check on every colouring of small cases.
- `data.coloring`: `proof_sha256` now points to `data.refutation` for checking the proof.

## 0.5.0 (2026-11-15)

- **`data.sequence`**: OEIS b-files as bars (log or linear), the new terms highlighted and checked against the stated
  `terms`, `first`, `last` and `count`; consecutive indices enforced; terms of up to 4000 digits.
- **`data.triangle`**: right triangles with rational sides (congruent numbers), checked in exact fractions: a² + b² = c²,
  a·b/2 = n, squarefree n, no repeats. Gallery: 5, 6, 7 and the 48-digit triangle of 157.
- **`math.sandpile`**: the identity of the sandpile group (Creutz's formula), checked e ⊕ e = e; a stated group order is
  checked against the number of spanning trees (exact Bareiss determinant), n ≤ 14.
- **Ships in `data.catalog`** (`check: "ship"`, `shift`): Conway's light, middle and heavy spaceships in the gallery.
- Readers refuse numbers of more than 4000 digits with a message (Python 3.11+ refuses to convert more than 4300).

## 0.4.0 (2026-11-15)

- **`data.instances`**: instance masks (COCO RLE, compressed or not, or cells) drawn only after they are checked: no
  empty mask, no shared pixel, one-to-one matching by IoU > 1/2, stated TP/FP/FN and PQ equal to the exact values
  (fractions), and captions (`expect`) equal to the data's meta. `compare` draws truth and prediction on one panel.
  New input format `instances`; `rle_string_from_counts` / `rle_counts_from_string` in `exactfig.data.io`, checked
  against pycocotools. Gallery: a synthetic scene and its comparison (PQ 0.4670).
- **`data.coloring`**: colourings of 1..n — the witnesses a SAT solver returns — drawn only after they are checked: no
  colour holds an arithmetic progression of its length (van der Waerden numbers, one length per colour allowed) or a sum
  x + y (Schur numbers; weak Schur with `distinct`). `proof_sha256` records the SHA-256 of the proof of the other half of
  the theorem. New input format `coloring`. Gallery: a SAT witness for w(4; 2,3,3,3) = 40 (OEIS A217008) naming its
  DRAT proof, and a partition showing S(3) ≥ 13. Tested against W(2;3) = 9, S(2) = 4 and WS(2) = 8 by brute force.

## 0.3.0 (2026-11-15)

- **Mistakes end in a clear message, never a traceback.** One line `exactfig: what and why`, and exit codes 0 / 1 (verify
  found a difference) / 2 (input or environment refused) / 3 (internal error; `EXACTFIG_DEBUG=1` shows the traceback) /
  130 (interrupted). A new test, `tests/misuse_bench.py`, runs more than 80 real mistakes, one process each.
- **Security:** a recipe's `output` must be a relative path inside its folder, with the extension of what is written;
  before, `"../x.png"` or an absolute path wrote outside the output folder.
- **`verify` of a manifest that does not exist, or of a path that is not in it, now fails**; before, it reported
  "0/0 assets reproduced exactly" and exited 0, so a typo in a CI job would have passed.
- Animations and simulations over the limits are refused **before** computing (a 1024² × 1000-frame animation used to
  run for many minutes and then be refused); a new limit of 400 million cell-steps for simulations.
- Text files (recipes, manifests, CSV, JSON, catalogues) may be UTF-8 with or without a BOM, or UTF-16 with a BOM (what
  Notepad and Windows PowerShell 5 write); other encodings are refused with how to fix them. Decimal commas get a hint.
- The PNG reader refuses truncated, corrupted (checksums, image data) and oversized files with a message, and never
  inflates more data than the image can hold. Malformed inline palettes and manifests are refused with a message.
- **`data.catalog`**: a catalogue of cell patterns (one per line, `WxH: rows`) drawn as a mosaic only after it is checked
  against the recipe: still lifes or oscillators of an exact period under a Life-like rule (simulated on the infinite
  plane), strict rather than pseudo still lifes, the population of every pattern, the number of patterns (the sequence
  term) and no repeats up to symmetry. A refusal names the first pattern that fails. New input format `catalog`.
  Gallery: the 49 strict still lifes of 14 cells under Move (OEIS A175001(14) = 49). Tested against the classical still
  lifes and oscillators of Conway's Life and the counts of OEIS A019473 for n ≤ 7.
- Licensed under the Apache License 2.0 (`LICENSE`), declared in `pyproject.toml` and `CITATION.cff`.
- Continuous integration: the test suite and `exactfig selftest` on Linux, macOS and Windows, and the gallery verified
  bit for bit on Linux.
- Tests: `cbrt` is checked against the exact cube root (within 1 ulp) instead of the platform's `math.cbrt`, which is
  itself a few ulp off in glibc; the example PNG is compared by pixels, as `verify` does, since zlib builds compress
  differently (Python 3.14 on Windows).
- Continuous integration runs on the Node 24 versions of the GitHub actions (`actions/checkout@v5`,
  `actions/setup-python@v6`); the Node 20 ones are deprecated.

## 0.2.0 (2026-10-18)

First complete release under the name **exactfig**.

- **Reproducibility.** Portable transcendental functions (`fmath`, after fdlibm, ≤ 1 ulp for sin…log2, 2 ulp for cbrt) so a recipe gives the same bits
  on every platform; checked on x86-64 and ARM64. `exactfig selftest` checks a machine in a few seconds.
- **Data.** CSV, Netpbm PGM/PPM, NumPy `.npy`, JSON and PNG inputs, pinned by SHA-256 in the recipe. `data.field`
  (colour, hill-shading, iso-lines), `data.scatter` (exact Delaunay reconstruction), `data.image` (linear-light
  resampling, median-cut and k-means palettes, Sobel outlines), `anim.frames`.
- **Animations.** GIF and APNG written and read by exactfig, verified frame by frame: Life-like automata, the wave
  equation, the Lorenz system, the heat equation on data, Fourier epicycles. MP4 through FFmpeg for sharing.
- **Layers and editing.** `compose` (over, under, mask), `draw.annotate`, `exactfig edit`, per-entry history.
- **Mathematics.** Phase portraits, logistic bifurcations, the Ulam spiral, modular multiplication circles, Fourier
  partial sums and the Gibbs phenomenon.
- **Lean 4.** Kernel-checked facts about the line algorithm and Life, whose outputs are drawn and cross-checked.
- **Architecture.** A pure functional core enforced by tests; every mathematical claim tested against an independent fact.

## 0.1.0

Procedural pixel art and music with verifiable provenance (the initial import).
