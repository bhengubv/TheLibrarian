//! The two GC programs a Go image needs: `runtime.gcdata` and `runtime.gcbss`.
//!
//! ## What they are for
//!
//! The garbage collector scans the global variables, and to scan them it has
//! to know which words in them are pointers. Nothing in any object says: a
//! symbol carries its Go TYPE, and the type carries the pointer layout. Making
//! the two section-wide maps out of all those per-symbol layouts is the
//! LINKER'S job - `cmd/link/internal/ld/data.go` does it in `dodata`, between
//! allocating `.data` and allocating `.noptrbss`.
//!
//! ## What it cost to find that out
//!
//! The moduledata has a `gcdata` and a `gcbss` field, and this linker looked
//! both up by name in the image, found nothing, and wrote zero. Nothing
//! complained. Then `runtime.modulesinit`, five instructions into the
//! runtime's own start-up, did this:
//!
//! ```text
//! md.gcdatamask = progToPointerMask((*byte)(unsafe.Pointer(md.gcdata)), md.edata-md.data)
//! ```
//!
//! and `runGCProg` dereferenced address zero. A five-megabyte image, 73,000
//! relocations written, the pclntab verified the way the runtime verifies it -
//! and a segmentation fault in the garbage collector before `main` existed,
//! because two of thirty-five moduledata fields were a default rather than a
//! value.
//!
//! ## The format
//!
//! A GC program is a bit stream, one bit per pointer-sized word, encoded as a
//! tiny Lempel-Ziv program. From `cmd/internal/gcprog/gcprog.go`:
//!
//! ```text
//! 00000000           stop
//! 0nnnnnnn           emit n bits from the next (n+7)/8 bytes, least
//!                    significant bit first
//! 10000000 n c       repeat the previous n bits c times; n and c are varints
//! 1nnnnnnn c         repeat the previous n bits c times; c is a varint
//! ```
//!
//! The repeat codes are what make this a program rather than a bitmap: a
//! megabyte of scalar data is three bytes.
//!
//! ## Where the bits come from
//!
//! Every symbol in the writable regions has a Go type, hanging off it as an
//! aux record of kind `AuxGotype`. The type descriptor's own bytes give its
//! pointer extent and its kind, and a relocation at offset 32 points at the
//! bitmap. Arrays and structs are walked rather than read, because their
//! descriptors hold a layout and not a mask - which is exactly what
//! `GCProg.AddType` does.

use crate::golayout::{sym_of, Image, Placed, Region, SymId};
use crate::golink::{Program, Resolved};
use crate::goobj::SymRef;

/// A word is eight bytes, and one bit of a GC program describes one word.
pub const PTR_SIZE: i64 = 8;

/// The aux kind that names a symbol's Go type.
///
/// `AuxGotype` is the first of the aux kinds in
/// `cmd/internal/goobj/objfile.go`, so it is zero - and zero is also what an
/// absent kind reads as, which is why the aux list is searched for it rather
/// than indexed.
pub const AUX_GOTYPE: u8 = 0;

/// The longest literal run one code can carry.
const MAX_LITERAL: usize = 127;

/// Offsets into a type descriptor, `internal/abi.Type`, for a 64-bit target.
///
/// From `cmd/link/internal/ld/decodesym.go` and `internal/abi/compiletype.go`,
/// which compute them from the pointer size rather than stating them. At
/// eight bytes: `CommonSize` is `4*8 + 8 + 8` = 48.
pub mod ty {
    /// `Size_ uintptr`
    pub const SIZE: usize = 0;
    /// `PtrBytes uintptr` - how many leading bytes of the type can hold a
    /// pointer. Zero means the type has none, and a type with none has no
    /// business in a scanned region.
    pub const PTR_BYTES: usize = 8;
    /// `TFlag` - `2*PtrSize + 4`.
    pub const TFLAG: usize = 20;
    /// `Kind_` - `2*PtrSize + 7`.
    pub const KIND: usize = 23;
    /// `GCData *byte` - `2*PtrSize + 8 + PtrSize`. Not a value in the data: a
    /// RELOCATION at this offset, whose target symbol's bytes are the bitmap.
    pub const GC_DATA: usize = 32;
    /// `sizeof(abi.Type)`, which is where a kind's extra fields begin.
    pub const COMMON_SIZE: usize = 48;
    /// One `abi.StructField`: a name, a type and an offset.
    pub const STRUCT_FIELD_SIZE: usize = 24;
    /// `sizeof(abi.UncommonType)`: `4 + 2 + 2 + 4 + 4`.
    pub const UNCOMMON_SIZE: usize = 16;
    /// The mask bit that says an `UncommonType` follows the kind's fields.
    pub const TFLAG_UNCOMMON: u8 = 1 << 0;
    /// The mask bit that says the bitmap is built at run time instead of
    /// being in the image. A linker cannot copy a mask that does not exist
    /// yet, and Go's own refuses this case too.
    pub const TFLAG_GC_MASK_ON_DEMAND: u8 = 1 << 4;
}

/// The kinds this walks into rather than reading a mask for.
pub mod kind {
    /// `abi.Array` - the eighteenth kind, counting `Invalid` as zero.
    pub const ARRAY: u8 = 17;
    /// `abi.Struct`.
    pub const STRUCT: u8 = 25;
}

/// An encoder for a GC program.
///
/// A direct translation of `cmd/internal/gcprog.Writer`. The literal buffer is
/// what makes the output compact: bits accumulate until a repeat or the end
/// forces them out, so a run of scalars costs one code rather than one byte.
pub struct Writer {
    out: Vec<u8>,
    /// How many bits the program emits so far. Every index is checked against
    /// it, because a program that describes the wrong number of words is a
    /// mask the collector reads off the end of.
    index: i64,
    lits: Vec<u8>,
}

impl Default for Writer {
    fn default() -> Self {
        Writer::new()
    }
}

impl Writer {
    /// A writer with nothing in it.
    pub fn new() -> Self {
        Writer {
            out: Vec::new(),
            index: 0,
            lits: Vec::with_capacity(MAX_LITERAL),
        }
    }

    /// How many bits have been described.
    pub fn bits(&self) -> i64 {
        self.index
    }

    fn lit(&mut self, bit: u8) {
        if self.lits.len() == MAX_LITERAL {
            self.flush();
        }
        self.lits.push(bit);
        self.index += 1;
    }

    /// Write the pending literal bits: a count, then the bits packed least
    /// significant first.
    fn flush(&mut self) {
        if self.lits.is_empty() {
            return;
        }
        self.out.push(self.lits.len() as u8);
        let mut bits = 0u8;
        for (i, b) in self.lits.iter().enumerate() {
            bits |= b << (i % 8);
            if (i + 1) % 8 == 0 {
                self.out.push(bits);
                bits = 0;
            }
        }
        if self.lits.len() % 8 != 0 {
            self.out.push(bits);
        }
        self.lits.clear();
    }

    fn varint(&mut self, mut v: i64) {
        while v >= 0x80 {
            self.out.push(0x80 | (v as u8));
            v >>= 7;
        }
        self.out.push(v as u8);
    }

    /// Record that the words from here to `index` are scalars.
    pub fn zero_until(&mut self, index: i64) -> Result<(), String> {
        if index < self.index {
            return Err(format!(
                "a GC program was asked to describe word {index} after it had \
already described {}. The words of a section are described in address order, \
so this means two symbols were visited out of order or one overlaps another",
                self.index
            ));
        }
        let skip = index - self.index;
        if skip == 0 {
            return Ok(());
        }
        // A short run is cheaper as literals than as a repeat, which needs a
        // literal of its own to repeat.
        if skip < 4 * 8 {
            for _ in 0..skip {
                self.lit(0);
            }
            return Ok(());
        }
        self.lit(0);
        self.flush();
        self.repeat(1, skip - 1);
        Ok(())
    }

    /// Record that word `index` holds a pointer.
    pub fn ptr(&mut self, index: i64) -> Result<(), String> {
        self.zero_until(index)?;
        self.lit(1);
        Ok(())
    }

    /// Repeat the last `n` bits `c` more times.
    pub fn repeat(&mut self, n: i64, c: i64) {
        if n == 0 || c == 0 {
            return;
        }
        self.flush();
        if n < 128 {
            self.out.push(0x80 | n as u8);
        } else {
            self.out.push(0x80);
            self.varint(n);
        }
        self.varint(c);
        self.index += n * c;
    }

    /// Describe the rest of a region of `size` bytes as scalars and finish.
    ///
    /// The stop code is not optional: `runGCProg` reads until it sees one, so
    /// a program without it runs into whatever was placed next.
    pub fn end(mut self, size: i64) -> Result<Vec<u8>, String> {
        self.zero_until(size / PTR_SIZE)?;
        self.flush();
        self.out.push(0);
        Ok(self.out)
    }
}

/// Which definition a reference made by object `oi` points at, as an id.
///
/// The table comes from the resolution rather than being guessed at; see
/// [`crate::golink::Resolved::Anonymous`] for what the guessing cost.
fn id_of(p: &Program, img: &Image, oi: usize, r: SymRef) -> Option<SymId> {
    match p.resolve(oi, r) {
        Ok(Resolved::Named { name, abi }) => img.id_of_name.get(&(name, abi)).copied(),
        Ok(Resolved::Anonymous {
            object,
            table,
            index,
        }) => Some(SymId {
            object,
            table,
            index,
        }),
        _ => None,
    }
}

/// The symbol a relocation at `off` in `id`'s data points at.
fn target_at(p: &Program, img: &Image, id: SymId, off: usize) -> Option<SymId> {
    let s = sym_of(p, id)?;
    let r = s.relocs.iter().find(|r| r.off as usize == off)?;
    id_of(p, img, id.object, r.sym)
}

/// A little-endian `u64` out of a symbol's own bytes.
fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    let b: [u8; 8] = data.get(at..at + 8)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

/// The Go type of a placed symbol, if it declares one.
fn gotype_of(p: &Program, img: &Image, pl: &Placed) -> Option<SymId> {
    let s = sym_of(p, pl.id)?;
    let a = s.aux.iter().find(|a| a.kind == AUX_GOTYPE)?;
    id_of(p, img, pl.id.object, a.sym)
}

/// Symbols the linker itself lays out in a scanned region and which carry no
/// Go type, because no Go declaration made them.
///
/// Go's own linker names the same six and passes over them. Anything else
/// without a type in a scanned region is a real gap, so it is reported.
const UNTYPED_BY_DESIGN: &[&str] = &[
    "runtime.data",
    "runtime.edata",
    "runtime.bss",
    "runtime.ebss",
    "runtime.gcdata",
    "runtime.gcbss",
];

/// Add one type's pointer bits at byte offset `off` within the region.
///
/// Recursive, because an array's descriptor gives an element type and a count
/// and a struct's gives a field list: neither carries a mask of its own. An
/// array repeats its element's description rather than restating it, which is
/// what the repeat code is for.
fn add_type(
    p: &Program,
    img: &Image,
    w: &mut Writer,
    off: i64,
    t: SymId,
    depth: usize,
) -> Result<(), String> {
    // A type that contains itself cannot exist, but a malformed descriptor
    // could make this walk forever, and a linker that hangs is worse than one
    // that refuses.
    if depth > 64 {
        return Err("a type descriptor nests more than 64 deep, which no Go \
type does: the walk is following something that is not a type"
            .into());
    }
    let Some(ts) = sym_of(p, t) else {
        return Err("a symbol's Go type resolved to no definition".into());
    };
    let data = &ts.data;
    let Some(ptr_bytes) = u64_at(data, ty::PTR_BYTES) else {
        return Err(format!(
            "a type descriptor is {} bytes, and the pointer extent is at {}. \
A descriptor shorter than its own common fields is not a type",
            data.len(),
            ty::PTR_BYTES
        ));
    };
    if ptr_bytes == 0 {
        // Nothing to describe. Go treats this as an error because such a
        // symbol belongs in a no-pointer region, but it is a placement
        // question rather than a program one, and the bits are the same
        // either way.
        return Ok(());
    }
    let nptr = ptr_bytes as i64 / PTR_SIZE;
    let kind = data.get(ty::KIND).copied().unwrap_or(0);
    let tflag = data.get(ty::TFLAG).copied().unwrap_or(0);

    match kind {
        kind::ARRAY => {
            let Some(elem) = target_at(p, img, t, ty::COMMON_SIZE) else {
                return Err("an array type names no element type".into());
            };
            let n = u64_at(data, ty::COMMON_SIZE + 2 * PTR_SIZE as usize).unwrap_or(0) as i64;
            add_type(p, img, w, off, elem, depth + 1)?;
            if n > 1 {
                let es = sym_of(p, elem).ok_or("an array's element type has no definition")?;
                let elem_size = u64_at(&es.data, ty::SIZE).unwrap_or(0) as i64;
                if elem_size == 0 {
                    return Err("an array's element type is zero bytes, so the \
repeat that describes the rest of the array would describe nothing"
                        .into());
                }
                w.zero_until((off + elem_size) / PTR_SIZE)?;
                w.repeat(elem_size / PTR_SIZE, n - 1);
            }
            Ok(())
        }
        kind::STRUCT => {
            let nfield = u64_at(data, ty::COMMON_SIZE + 2 * PTR_SIZE as usize).unwrap_or(0) as usize;
            // The field array sits after the struct kind's own fields, and
            // after the uncommon block when the flag says there is one. A
            // reader that skips that block when it is present reads the first
            // field out of the middle of it.
            let mut base = ty::COMMON_SIZE + 4 * PTR_SIZE as usize;
            if tflag & ty::TFLAG_UNCOMMON != 0 {
                base += ty::UNCOMMON_SIZE;
            }
            for i in 0..nfield {
                let at = base + i * ty::STRUCT_FIELD_SIZE;
                let Some(ft) = target_at(p, img, t, at + PTR_SIZE as usize) else {
                    continue;
                };
                let fs = sym_of(p, ft).ok_or("a struct field's type has no definition")?;
                if u64_at(&fs.data, ty::PTR_BYTES).unwrap_or(0) == 0 {
                    continue;
                }
                let foff = u64_at(data, at + 2 * PTR_SIZE as usize).unwrap_or(0) as i64;
                add_type(p, img, w, off + foff, ft, depth + 1)?;
            }
            Ok(())
        }
        _ => {
            if tflag & ty::TFLAG_GC_MASK_ON_DEMAND != 0 {
                return Err("a type's pointer mask is marked as built on \
demand, so it is not in the image for the linker to copy"
                    .into());
            }
            let Some(mask_id) = target_at(p, img, t, ty::GC_DATA) else {
                return Err(format!(
                    "a type with {ptr_bytes} pointer byte(s) has no \
relocation at offset {} naming its bitmap, and the bitmap is not a value in \
the descriptor - it is whatever that relocation points at",
                    ty::GC_DATA
                ));
            };
            let ms = sym_of(p, mask_id).ok_or("a type's bitmap has no definition")?;
            for i in 0..nptr {
                let byte = (i / 8) as usize;
                let Some(b) = ms.data.get(byte) else {
                    return Err(format!(
                        "a type claims {nptr} pointer word(s) and its bitmap \
is {} byte(s), which covers {}",
                        ms.data.len(),
                        ms.data.len() * 8
                    ));
                };
                if (b >> (i % 8)) & 1 != 0 {
                    w.ptr(off / PTR_SIZE + i)?;
                }
            }
            Ok(())
        }
    }
}

/// What building one region's program found.
pub struct Built {
    /// The program itself.
    pub bytes: Vec<u8>,
    /// How many symbols contributed bits.
    pub typed: usize,
    /// Symbols in the region with no Go type, which Go's own linker refuses.
    pub untyped: Vec<String>,
}

/// Build the GC program for one region.
///
/// Only [`Region::Data`] and [`Region::Bss`] need one: the no-pointer regions
/// are named for the fact that they have no pointers, and the collector never
/// asks about them.
///
/// The symbols are visited in ADDRESS ORDER. The program is a single stream of
/// bits from the start of the region, so a symbol visited out of order would
/// have to describe a word already described, which [`Writer::zero_until`]
/// refuses by name.
pub fn build(p: &Program, img: &Image, region: Region) -> Result<Built, String> {
    let (start, end) = *img
        .bounds
        .get(&region)
        .ok_or_else(|| format!("{region:?} has no bounds, so its size is not known"))?;
    let mut syms: Vec<&Placed> = img.placed.iter().filter(|pl| pl.region == region).collect();
    syms.sort_by_key(|pl| (pl.addr, pl.size));

    let mut w = Writer::new();
    let mut typed = 0usize;
    let mut untyped: Vec<String> = Vec::new();
    for pl in syms {
        match gotype_of(p, img, pl) {
            Some(t) => {
                add_type(p, img, &mut w, (pl.addr - start) as i64, t, 0)?;
                typed += 1;
            }
            None => {
                if !UNTYPED_BY_DESIGN.contains(&pl.name.as_str()) && pl.size > 0 {
                    let n = if pl.name.is_empty() {
                        format!("(unnamed, {} bytes)", pl.size)
                    } else {
                        pl.name.clone()
                    };
                    untyped.push(n);
                }
            }
        }
    }
    let bytes = w.end((end - start) as i64)?;
    Ok(Built {
        bytes,
        typed,
        untyped,
    })
}

/// Walk a GC program and count the bits it describes.
///
/// The same walk `progbits` in `cmd/internal/gcprog` does, and here for the
/// same reason: a program is checkable against the number of words it was
/// supposed to cover, and a program that is wrong about that is a mask the
/// collector reads past the end of.
pub fn bits_of(prog: &[u8]) -> Result<i64, String> {
    let mut n = 0i64;
    let mut i = 0usize;
    let read_varint = |p: &[u8], i: &mut usize| -> i64 {
        let mut v = 0i64;
        let mut shift = 0u32;
        while *i < p.len() {
            let c = p[*i];
            *i += 1;
            v |= i64::from(c & 0x7f) << shift;
            shift += 7;
            if c & 0x80 == 0 {
                break;
            }
        }
        v
    };
    while i < prog.len() {
        let x = prog[i];
        i += 1;
        if x == 0 {
            return Ok(n);
        }
        if x & 0x80 == 0 {
            let count = x as usize;
            n += count as i64;
            i += (count + 7) / 8;
            continue;
        }
        let mut nbit = i64::from(x & 0x7f);
        if nbit == 0 {
            nbit = read_varint(prog, &mut i);
        }
        let count = read_varint(prog, &mut i);
        n += nbit * count;
    }
    Err("a GC program with no stop code: `runGCProg` reads until it finds \
one, so this one would run into whatever was placed after it"
        .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The offsets are computed from the pointer size in Go's own source, so
    /// they are pinned here at eight bytes against what those formulas give.
    #[test]
    fn the_type_offsets_are_what_gos_formulas_give_at_eight_bytes() {
        // CommonSize(8) = 4*8 + 8 + 8
        assert_eq!(ty::COMMON_SIZE, 4 * 8 + 8 + 8);
        // TFlagOff(8) = 2*8 + 4
        assert_eq!(ty::TFLAG, 2 * 8 + 4);
        // decodetypeKind reads p[2*PtrSize + 7]
        assert_eq!(ty::KIND, 2 * 8 + 7);
        // decodetypeGcmask reads the relocation at 2*PtrSize + 8 + PtrSize
        assert_eq!(ty::GC_DATA, 2 * 8 + 8 + 8);
        // StructFieldSize(8) = 3*8, UncommonSize() = 4+2+2+4+4
        assert_eq!(ty::STRUCT_FIELD_SIZE, 3 * 8);
        assert_eq!(ty::UNCOMMON_SIZE, 4 + 2 + 2 + 4 + 4);
        // RTypeSize(Struct, 8) = CommonSize + 4*PtrSize
        assert_eq!(ty::COMMON_SIZE + 4 * 8, 80);
    }

    /// A program with no pointers in it at all: one run of scalars and a stop.
    #[test]
    fn an_empty_region_is_a_stop_and_nothing_else() {
        let prog = Writer::new().end(0).expect("a program");
        assert_eq!(prog, vec![0]);
        assert_eq!(bits_of(&prog).expect("walkable"), 0);
    }

    /// Four words, the second a pointer. Read back by the same walk the
    /// runtime does.
    #[test]
    fn a_pointer_in_the_middle_is_described_as_one_bit() {
        let mut w = Writer::new();
        w.ptr(1).expect("the second word");
        let prog = w.end(4 * 8).expect("a program");
        assert_eq!(bits_of(&prog).expect("walkable"), 4);
        // ONE LITERAL RUN OF FOUR, not two: `end` describes the rest of the
        // region before it writes the stop code, so the two scalars after
        // the pointer are in the same run. The bits are packed least
        // significant first, so the pointer at word one is 0b0010.
        assert_eq!(prog[0], 4, "four literal bits");
        assert_eq!(prog[1], 0b0010, "the second of them is the pointer");
    }

    /// The repeat code is what keeps a large scalar region small.
    #[test]
    fn a_long_run_of_scalars_becomes_a_repeat_rather_than_bytes() {
        let mut w = Writer::new();
        // One pointer, then eight kilobytes of scalars.
        w.ptr(0).expect("the first word");
        let prog = w.end(8 * 1024).expect("a program");
        assert_eq!(bits_of(&prog).expect("walkable"), 1024);
        assert!(
            prog.len() < 16,
            "1024 words came to {} bytes, and a bitmap would be 128",
            prog.len()
        );
    }

    /// Going backwards is the error that catches a layout visited out of
    /// order, which is the one way to produce a mask that is wrong and
    /// well-formed.
    #[test]
    fn describing_a_word_twice_is_refused() {
        let mut w = Writer::new();
        w.ptr(4).expect("the fifth word");
        let e = w.ptr(2).expect_err("already past it");
        assert!(e.contains("address order"), "{e}");
    }

    /// Every bit the writer claims is a bit the walk finds, over a mixture of
    /// literals and repeats long enough to cross the 127-bit literal limit.
    #[test]
    fn the_writer_and_the_walk_agree_on_the_count() {
        let mut w = Writer::new();
        for i in 0..200i64 {
            if i % 3 == 0 {
                w.ptr(i).expect("in order");
            }
        }
        // The last pointer is word 198, so the writer has described 199
        // words before `end` pads the region out to 200.
        let want = w.bits();
        let prog = w.end(200 * 8).expect("a program");
        assert_eq!(want, 199, "up to and including the pointer at word 198");
        assert_eq!(bits_of(&prog).expect("walkable"), 200, "and then the rest");
    }

    #[test]
    fn a_program_with_no_stop_code_is_refused() {
        let e = bits_of(&[2, 0b10]).expect_err("no stop");
        assert!(e.contains("stop code"), "{e}");
    }

    /// The six names Go's own linker passes over, so a region that holds one
    /// of them is not reported as a gap.
    #[test]
    fn the_six_untyped_symbols_are_the_ones_gos_linker_names() {
        assert_eq!(UNTYPED_BY_DESIGN.len(), 6);
        for n in ["runtime.data", "runtime.edata", "runtime.gcbss"] {
            assert!(UNTYPED_BY_DESIGN.contains(&n), "{n}");
        }
    }

    /// Array and struct are the two kinds walked rather than read, and their
    /// numbers come from `internal/abi`'s own ordering.
    #[test]
    fn the_two_walked_kinds_have_gos_own_numbers() {
        // Invalid, Bool, Int, Int8, Int16, Int32, Int64, Uint, Uint8, Uint16,
        // Uint32, Uint64, Uintptr, Float32, Float64, Complex64, Complex128,
        // Array
        assert_eq!(kind::ARRAY, 17);
        // ... Chan, Func, Interface, Map, Pointer, Slice, String, Struct
        assert_eq!(kind::STRUCT, 25);
    }
}
