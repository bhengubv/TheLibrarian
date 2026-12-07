//! What a unit will cost on THIS machine, before it is compiled.
//!
//! # The gap this fills, and the one it does not
//!
//! G-25: principles 1 and 2 say the machine is measured and the cost model is
//! corrected by measurement. `crate::assessments` does the measuring and
//! `crate::schedule` consumes two numbers out of it - and nothing anywhere
//! predicted anything, so there was no model for a measurement to correct.
//! `unit --cost` measures what a unit cost by COMPILING it, which is an answer
//! you can only have after you no longer need it.
//!
//! What this does not fill: it is not a cost model of the whole build. It
//! answers about one unit, which is the thing a scheduler and a person both
//! ask about, and it says what it is predicting FROM every time.
//!
//! # Why the coefficient is measured and not written down
//!
//! A model with a constant in it that somebody typed is a guess wearing a
//! number. This one is calibrated on the machine it is running on, in the run
//! that uses it: one unit is compiled for real, the time is divided by the
//! bytes the preprocessor produced, and that rate predicts the rest. The rate
//! is reported with every prediction, so a reader can see what the prediction
//! rests on - and `--verify` compiles the rest too and prints the error, which
//! is the correction principle 2 asks for, performed rather than promised.
//!
//! # Why preprocessed bytes and not source bytes
//!
//! MEASURED, and it is not close. A file of 200 lines that includes `<stdio.h>`
//! is 30,000 lines by the time the parser sees it, and a parser's work is in
//! what it parses. Source bytes would make two units with the same includes and
//! very different bodies look alike, which is the one distinction the figure
//! exists to draw.
//!
//! The preprocessor run is the cheap half - `crate::units` relies on the same
//! split for the Preprocessed scheme - so predicting costs a fraction of
//! compiling, which is what makes the prediction worth having at all.

use std::path::{Path, PathBuf};

/// What one unit's figures are, predicted or measured.
pub struct Row {
    pub unit: PathBuf,
    /// Bytes the preprocessor produced, which is what the parser reads.
    pub bytes: usize,
    /// Files the unit opened.
    pub files: usize,
    /// Microseconds this is expected to take.
    pub predicted_us: u128,
    /// Microseconds it actually took, where it was compiled.
    pub measured_us: Option<u128>,
}

impl Row {
    /// How far out the prediction was, as a percentage, where both are known.
    ///
    /// Signed, because the direction matters to a scheduler: a prediction that
    /// is too low oversubscribes the machine and one that is too high leaves it
    /// idle, and those are not the same mistake.
    pub fn error_percent(&self) -> Option<i64> {
        let m = self.measured_us?;
        if m == 0 {
            return None;
        }
        Some(((self.predicted_us as i64 - m as i64) * 100) / m as i64)
    }
}

/// The rate this machine compiles at, and what it was measured from.
///
/// TWO NUMBERS AND NOT ONE, and the second is the whole difference between a
/// model and a ratio. MEASURED: calibrating on `collection/calculator/calc.c`
/// - 521 bytes preprocessed, 14,236 microseconds - gives 27,980 us per
/// kibibyte, and a 30 KiB unit does not take 820 milliseconds. Almost all of
/// that 14 ms is FIXED: opening a file, starting the preprocessor, writing an
/// output. One point cannot tell a fixed cost from a per-byte one, so it
/// charges the whole fixed cost to the bytes and predicts nonsense for
/// anything bigger than what it calibrated on.
///
/// So with two units of different sizes this solves
/// `us = fixed + per_kib * kib` from the smallest and the largest, and with
/// one it says the fixed cost is unseparated rather than pretending otherwise.
pub struct Rate {
    /// Microseconds a compile costs before it has read a byte of the unit.
    pub fixed_us: f64,
    /// Microseconds per kibibyte of preprocessed source, over and above that.
    pub us_per_kib: f64,
    /// The points the rate came from, smallest first: unit, bytes, measured.
    pub from: Vec<(PathBuf, usize, u128)>,
    /// False when one point was all there was, so `fixed_us` is zero because
    /// nothing could separate it and `us_per_kib` carries everything.
    pub separated: bool,
}

impl Rate {
    /// What this rate says a unit of `bytes` will cost.
    pub fn predict_us(&self, bytes: usize) -> u128 {
        let us = self.fixed_us + self.us_per_kib * (bytes as f64 / 1024.0);
        if us < 0.0 { 0 } else { us as u128 }
    }

    pub fn line(&self) -> String {
        let mut s = format!(
            "rate	fixed_us={:.0}	us_per_kib={:.1}	separated={}",
            self.fixed_us, self.us_per_kib, self.separated
        );
        for (p, bytes, us) in &self.from {
            s.push_str(&format!(
                "	point={}:{}b:{}us",
                p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
                bytes,
                us
            ));
        }
        if !self.separated {
            s.push_str(if self.from.len() < 2 {
                "	why=one point cannot tell a fixed cost from a per-byte one, so every microsecond of it is charged to the bytes"
            } else {
                "	why=the two points fit a line whose fixed term is not positive, which is not a fixed cost but the per-byte term absorbing something the bytes do not explain - the file count, most likely. The line is still used inside the range it was fitted over"
            });
        }
        s
    }
}

/// Preprocess one unit and say how much there is to parse.
///
/// The system include path has to be GIVEN. `crate::identity`'s rule, and the
/// reason `src/cc/sysinclude.sh` exists: a toolchain path that changes the
/// result is a declared fact and not something a compiler goes looking for.
fn weigh(unit: &Path, flags: &[String]) -> Result<(usize, usize), String> {
    let out = std::env::temp_dir().join(format!(
        "librarian-cost-{}-{}.i",
        unit.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "u".into()),
        std::process::id()
    ));
    // THE DRIVER'S OWN MEMORY LINE IS TURNED OFF HERE. G-59 has `cc` report
    // its peak by default, and a command that drives `cc` twice per unit
    // would otherwise print a figure of its own in the middle of this table.
    let mut args: Vec<String> = vec!["-E".into(), "--no-memory-report".into()];
    args.extend(flags.iter().cloned());
    args.push(unit.display().to_string());
    args.push("-o".into());
    args.push(out.display().to_string());
    let produced = crate::cc::driver::run_capturing(&args)?;
    let bytes = std::fs::metadata(&out).map(|m| m.len() as usize).unwrap_or(0);
    let _ = std::fs::remove_file(&out);
    Ok((bytes, produced.opened.len()))
}

/// Compile one unit for real and say what it took.
///
/// `-S` rather than `-c`, deliberately: assembling is somebody else's program
/// and its time is not this compiler's cost. G-40 is the row that says so.
fn compile_us(unit: &Path, flags: &[String]) -> Result<u128, String> {
    let out = std::env::temp_dir().join(format!(
        "librarian-cost-{}-{}.s",
        unit.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "u".into()),
        std::process::id()
    ));
    let mut args: Vec<String> = vec!["-S".into(), "--no-memory-report".into()];
    args.extend(flags.iter().cloned());
    args.push(unit.display().to_string());
    args.push("-o".into());
    args.push(out.display().to_string());
    let t = std::time::Instant::now();
    crate::cc::driver::run(&args)?;
    let us = t.elapsed().as_micros();
    let _ = std::fs::remove_file(&out);
    Ok(us)
}

/// Measure this machine's compile rate from the units given.
///
/// With two or more of different sizes it uses the SMALLEST and the LARGEST,
/// because the further apart the points are the less a timing wobble on either
/// moves the slope. With one it cannot separate the fixed cost and says so.
pub fn calibrate(units: &[(PathBuf, usize)], flags: &[String]) -> Result<Rate, String> {
    let mut sorted: Vec<&(PathBuf, usize)> = units.iter().filter(|(_, b)| *b > 0).collect();
    if sorted.is_empty() {
        return Err("every unit preprocessed to nothing, so there is no rate to measure".into());
    }
    sorted.sort_by_key(|(_, b)| *b);
    let small = sorted[0];
    let large = sorted[sorted.len() - 1];

    // ONE DISCARDED COMPILE BEFORE ANYTHING IS TIMED.
    //
    // MEASURED, and it is the difference between a model and a bad one: with
    // the first timed compile also being the process's first compile, the
    // fixed term came out at 11,428 us and the predictions for two units in
    // between were +155% and +39% out. The first compile in a process pays
    // one-off costs nothing after it pays - page faults on code that has not
    // run, allocator arenas that do not exist yet - and charging those to
    // `fixed` makes every later unit look dearer than it is.
    //
    // The smaller unit is used for the warm-up because it is the cheaper way
    // to pay for it.
    let _ = compile_us(&small.0, flags)?;
    let small_us = compile_us(&small.0, flags)?;
    if small.1 == large.1 {
        return Ok(Rate {
            fixed_us: 0.0,
            us_per_kib: small_us as f64 / (small.1 as f64 / 1024.0),
            from: vec![(small.0.clone(), small.1, small_us)],
            separated: false,
        });
    }
    let large_us = compile_us(&large.0, flags)?;
    let d_kib = (large.1 as f64 - small.1 as f64) / 1024.0;
    let per_kib = (large_us as f64 - small_us as f64) / d_kib;
    let fixed = small_us as f64 - per_kib * (small.1 as f64 / 1024.0);
    Ok(Rate {
        fixed_us: fixed,
        us_per_kib: per_kib,
        from: vec![
            (small.0.clone(), small.1, small_us),
            (large.0.clone(), large.1, large_us),
        ],
        // SEPARATED MEANS SEPARATED, AND A NEGATIVE INTERCEPT IS NOT.
        //
        // MEASURED 2026-12-04: calc.c (521 preprocessed bytes, 1 file) against
        // a unit that includes <stdio.h> (11,074 bytes, 41 files) fits a line
        // whose intercept is -1,301 us. A compile cannot cost less than nothing
        // before it has read a byte, so that number is not a fixed cost - it is
        // the per-byte term absorbing something the bytes do not explain, which
        // here is forty files' worth of opening and closing. The line still
        // predicts inside the range it was fitted over, so it is kept and used;
        // what is not kept is the CLAIM to have separated the two costs.
        separated: fixed > 0.0,
    })
}

/// `librarian cost <unit>... [--verify] [--] [flags...]`
pub fn run(args: &[String]) -> Result<(), String> {
    let mut units: Vec<PathBuf> = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let mut verify = false;
    let mut after = false;
    // A FLAG THAT TAKES ITS VALUE AS A SEPARATE WORD HAS TO CARRY IT.
    //
    // MEASURED 2026-12-04: `cost a.c b.c -isystem /usr/include` read
    // `/usr/include` as a THIRD UNIT, because it does not start with a dash.
    // The run then died with `stdio.h: no such file on the include path` - the
    // include path had been handed over and then taken apart. `-isystem` is
    // how `src/cc/sysinclude.sh` declares the toolchain, so this was the one
    // flag the thing most needed.
    const TAKES_A_VALUE: &[&str] = &["-I", "-D", "-U", "-isystem", "-include", "-iquote"];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if after {
            flags.push(a.clone());
            i += 1;
            continue;
        }
        match a.as_str() {
            "--" => after = true,
            "--verify" => verify = true,
            f if TAKES_A_VALUE.contains(&f) => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{f} needs a value"));
                };
                flags.push(f.to_string());
                flags.push(v.clone());
                i += 2;
                continue;
            }
            // Forwarded, not discovered: see `weigh`.
            f if f.starts_with('-') => flags.push(f.to_string()),
            other => units.push(PathBuf::from(other)),
        }
        i += 1;
    }
    if units.is_empty() {
        return Err("cost needs at least one unit, and two to be worth asking: \
the first calibrates the rate and the rest are predicted from it"
            .into());
    }

    // THE MACHINE, MEASURED, AND THIS IS THE CONSUMER G-25 SAID DID NOT EXIST.
    // The directory the units are in is part of the machine - 039 compiled the
    // same unit nine times slower on a 9p mount - so the assessment is asked
    // about where the work actually is.
    let where_it_is = units[0]
        .parent()
        .map(|p| if p.as_os_str().is_empty() { PathBuf::from(".") } else { p.to_path_buf() })
        .unwrap_or_else(|| PathBuf::from("."));
    let described = crate::assessments::assess_for(&[where_it_is.clone()]);

    // WEIGHED FIRST, ALL OF THEM, BECAUSE THE RATE NEEDS TO KNOW WHICH IS
    // WHICH. Preprocessing is the cheap half; what it buys is a slope taken
    // between the two units furthest apart rather than a ratio off one.
    let mut weighed: Vec<(PathBuf, usize, usize)> = Vec::new();
    for u in &units {
        let (bytes, files) = weigh(u, &flags)?;
        weighed.push((u.clone(), bytes, files));
    }
    let points: Vec<(PathBuf, usize)> =
        weighed.iter().map(|(p, b, _)| (p.clone(), *b)).collect();
    let rate = calibrate(&points, &flags)?;
    println!("{}", rate.line());
    // What the machine says about the place the work is, printed beside the
    // rate because the rate was measured THERE and is not portable off it.
    for r in &described.resources {
        if r.name.starts_with("fs.") && r.name.ends_with(".stat_us") {
            println!("where\t{}={} us", r.name, r.value);
        }
    }
    // NO FOOTPRINT FIGURE HERE, and for the reason `librarian schedule` gives
    // at length: this process measured the machine before it compiled
    // anything, so its high-water mark is the assessment's and not a
    // compile's. `librarian cc` reports a compile's own.

    println!(
        "{:<34} {:>9} {:>6} {:>12} {:>12} {:>8}",
        "UNIT", "BYTES", "FILES", "PREDICTED US", "MEASURED US", "ERR %"
    );
    let mut rows: Vec<Row> = Vec::new();
    for (u, bytes, files) in &weighed {
        let predicted_us = rate.predict_us(*bytes);
        // A UNIT THE RATE CAME FROM IS NOT A PREDICTION AND SAYS SO. Its time
        // is already known, and a zero error on it would be the model marking
        // its own homework.
        let measured_us = match rate.from.iter().find(|(p, _, _)| p == u) {
            Some((_, _, us)) => Some(*us),
            None if verify => Some(compile_us(u, &flags)?),
            None => None,
        };
        rows.push(Row {
            unit: u.clone(),
            bytes: *bytes,
            files: *files,
            predicted_us,
            measured_us,
        });
    }
    for r in &rows {
        let measured = match r.measured_us {
            Some(m) => m.to_string(),
            None => "-".into(),
        };
        let err = match r.error_percent() {
            Some(e) => format!("{e:+}"),
            None => "-".into(),
        };
        let name = r
            .unit
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let name = if rate.from.iter().any(|(p, _, _)| p == &r.unit) {
            format!("{name} (calibration)")
        } else {
            name
        };
        println!(
            "{:<34} {:>9} {:>6} {:>12} {:>12} {:>8}",
            name, r.bytes, r.files, r.predicted_us, measured, err
        );
    }
    // THE CALIBRATION ROWS ARE MARKED, because a reader who cannot tell which
    // rows the rate came from cannot tell a prediction from a measurement.
    println!(
        "note\ta row marked (calibration) is a measurement the rate was taken from, not a prediction"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    fn write(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
        let p = dir.join(name);
        let mut f = std::fs::File::create(&p).expect("the unit is written");
        f.write_all(body.as_bytes()).expect("the unit is written");
        p
    }

    /// THE MODEL SEPARATES A FIXED COST FROM A PER-BYTE ONE.
    ///
    /// Three units of very different sizes, and what this asserts is the two
    /// things that would catch the mistakes worth catching: that the rate
    /// SEPARATES - which needs two points of different sizes and is the whole
    /// difference between a model and a ratio - and that a bigger unit is
    /// predicted to cost more. It does not assert an accuracy, which would
    /// make this a timing test; `--verify` is where accuracy is reported, and
    /// it read -4% and -7% on this machine.
    #[test]
    fn the_rate_separates_a_fixed_cost_from_a_per_byte_one() {
        let dir = std::env::temp_dir().join(format!("librarian-cost-t-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let small = write(&dir, "small.c", "int one(void) { return 1; }
");
        let mut big = String::new();
        for i in 0..400 {
            big.push_str(&format!("int f{i}(int a, int b) {{ return a + b * {i}; }}
"));
        }
        let large = write(&dir, "large.c", &big);

        let (sb, _) = super::weigh(&small, &[]).expect("the small unit is weighed");
        let (lb, _) = super::weigh(&large, &[]).expect("the large unit is weighed");
        assert!(
            lb > sb * 10,
            "the large unit has far more to parse: {lb} bytes against {sb}"
        );
        let rate = super::calibrate(&[(small, sb), (large, lb)], &[])
            .expect("the rate is measured");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            rate.separated,
            "two points of different sizes separate the fixed cost: {}",
            rate.line()
        );
        assert!(
            rate.us_per_kib > 0.0,
            "a measured per-byte rate is positive: {}",
            rate.line()
        );
        assert!(
            rate.predict_us(lb) > rate.predict_us(sb),
            "the larger unit is predicted to cost more: {}",
            rate.line()
        );
        // AND THE FIXED COST IS NOT THE WHOLE OF IT, which is what the
        // one-point version got wrong. A fixed term at or below zero would
        // mean the model learnt nothing from the second point.
        assert!(
            rate.fixed_us > 0.0,
            "a compile costs something before it reads a byte: {}",
            rate.line()
        );
    }
}
