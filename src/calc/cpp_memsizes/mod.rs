pub mod baiprog;
pub mod baniminfo;
pub mod baslist;
pub mod bchemical;
pub mod bdrop;
pub mod bgparamlist;
pub mod blifecondition;
pub mod bmodellist;
pub mod bphysics;
pub mod bphyssb;
pub mod brecipe;
pub mod brgconfiglist;
pub mod bshop;
pub mod bxml;
pub mod cpp_classes;

const ITER_CONST_WIIU: usize = 0x10;
const ITER_CONST_NX: usize = 0x20;

/// Checked arithmetic and validation helpers shared by the size calculators.
pub(crate) mod helpers {
    use roead::aamp::borrow::Parameter;

    /// Convert an AAMP integer parameter into a validated non-negative count.
    ///
    /// Returns `None` for negative or wrong-typed values instead of wrapping.
    #[inline]
    pub(crate) fn count(param: &Parameter) -> Option<usize> {
        usize::try_from(param.as_int::<i64>().ok()?).ok()
    }

    /// `*total += count * size`, checked. Returns `None` on overflow.
    #[inline]
    pub(crate) fn add_mul(total: &mut usize, count: usize, size: usize) -> Option<()> {
        *total = total.checked_add(count.checked_mul(size)?)?;
        Some(())
    }

    /// `*total += value`, checked. Returns `None` on overflow.
    #[inline]
    pub(crate) fn add(total: &mut usize, value: usize) -> Option<()> {
        *total = total.checked_add(value)?;
        Some(())
    }

    /// Format a name from `format_args!` without panicking; allocation or
    /// formatting failure yields `None` (fail closed).
    #[cfg(feature = "alloc")]
    #[inline]
    pub(crate) fn fmt_name(args: core::fmt::Arguments<'_>) -> Option<alloc::string::String> {
        use core::fmt::Write;
        let mut s = alloc::string::String::new();
        s.write_fmt(args).ok()?;
        Some(s)
    }
}
