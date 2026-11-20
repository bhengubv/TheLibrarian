//! `.eh_frame_hdr` — how an unwinder finds the frame it is standing in.
//!
//! A C++ or Swift program that throws, and a Swift runtime that walks its own
//! stack, both go through `_Unwind_Find_FDE`. That function does not search
//! `.eh_frame`: it calls `dl_iterate_phdr`, looks for a `PT_GNU_EH_FRAME`
//! segment, and reads the header this module writes. Without the segment
//! there is nothing to find and the unwinder gives up - which on Linux means
//! `std::terminate` for a C++ throw, and for Swift means its backtrace and
//! error paths stop working.
//!
//! `libswiftCore` is C++, so a static Swift link needs this and a C program
//! against glibc does not. That is why it was absent until Swift was tried.
//!
//! ## The header, and the table this does not build
//!
//! ```text
//! version           u8   always 1
//! eh_frame_ptr_enc  u8   how the pointer below is encoded
//! fde_count_enc     u8   how the count is encoded
//! table_enc         u8   how the table's entries are encoded
//! eh_frame_ptr      ...  where .eh_frame is
//! fde_count         ...  how many entries follow
//! table             ...  (initial_location, fde_address) pairs, SORTED
//! ```
//!
//! The table is a binary search index, and building it means parsing every
//! CIE in `.eh_frame` to learn each FDE's pointer encoding, then every FDE to
//! read its initial location. **This writes the header without the table**,
//! which the format provides for: an encoding of `DW_EH_PE_omit` in both
//! count and table fields says "there is no index", and the unwinder falls
//! back to walking `.eh_frame` from the pointer. That is slower per unwind
//! and exactly as correct, and `ld` emits the same shape when it is told not
//! to generate unwind info of its own.
//!
//! NOT RUN AND NOT MEASURED, like the rest of this stretch.

/// The one version of this header that exists.
pub const VERSION: u8 = 1;

/// A pointer relative to its own location, as a signed 32-bit value.
pub const DW_EH_PE_PCREL_SDATA4: u8 = 0x1b;

/// No value present.
pub const DW_EH_PE_OMIT: u8 = 0xff;

/// The segment type that holds this header.
pub const PT_GNU_EH_FRAME: u32 = 0x6474_e550;

/// The segment that says whether the stack is executable.
pub const PT_GNU_STACK: u32 = 0x6474_e551;

/// Build the header.
///
/// `at` is where the header itself will live and `eh_frame_at` is where
/// `.eh_frame` lives, both as addresses in the image. The pointer between
/// them is relative, which is what makes the header position-independent and
/// why both addresses have to be known before it can be written.
pub fn header(at: u64, eh_frame_at: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(8);
    out.push(VERSION);
    out.push(DW_EH_PE_PCREL_SDATA4);
    // No count and no table: the unwinder walks `.eh_frame` instead.
    out.push(DW_EH_PE_OMIT);
    out.push(DW_EH_PE_OMIT);
    // The pointer is relative to the byte after the four header bytes, which
    // is where it sits.
    let from = at + 4;
    let d = eh_frame_at as i64 - from as i64;
    let d32 = i32::try_from(d).map_err(|_| {
        format!(
            "`.eh_frame` is {d} bytes from the unwind header, and the pointer \
between them is a signed 32-bit displacement. The two have to be laid out \
within about two gigabytes of each other"
        )
    })?;
    out.extend(d32.to_le_bytes());
    Ok(out)
}

/// How long the header is, so space can be reserved before it is written.
pub const HEADER_SIZE: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_eight_bytes_and_says_it_has_no_table() {
        let h = header(0x1000, 0x2000).expect("a header");
        assert_eq!(h.len(), HEADER_SIZE);
        assert_eq!(h[0], VERSION);
        assert_eq!(h[1], DW_EH_PE_PCREL_SDATA4);
        assert_eq!(h[2], DW_EH_PE_OMIT, "no count");
        assert_eq!(h[3], DW_EH_PE_OMIT, "no table");
    }

    /// The pointer is relative to its own position, not to the header's
    /// start, which is one of the two easy mistakes in this format.
    #[test]
    fn the_pointer_is_relative_to_where_it_sits() {
        let h = header(0x1000, 0x2000).expect("a header");
        let d = i32::from_le_bytes(h[4..8].try_into().expect("4 bytes"));
        assert_eq!(d, 0x2000 - 0x1004, "relative to byte four, not byte zero");
    }

    #[test]
    fn a_frame_section_out_of_reach_is_refused() {
        // The pointer is relative to byte four, so 0x8000_0000 is still in
        // reach by three bytes - which is what the first version of this test
        // got wrong.
        assert!(header(0, 0x8000_0000).is_ok(), "0x7ffffffc fits");
        let e = header(0, 0x9000_0000).expect_err("too far");
        assert!(e.contains("two gigabytes"), "{e}");
    }
}
