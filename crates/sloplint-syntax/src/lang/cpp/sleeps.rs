//! `std::this_thread` sleeps, resolved through C++ name lookup visible in the file.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::funcs::{hides_global_name, std_directive_visible};
use crate::hooks::{
    Cx, FileSetKind, binary_operands, child_by_field, first_named_child_matching, has_child_kind,
    only_named_child_matching, pos_of, slice, text, trimmed,
};
use crate::lang::c_family::{CPP_DECLARATORS, unwrap};

const SEGMENTS: usize = 4;
const MACRO_NAMES: &[&str] = &["std", "this_thread", "chrono", "sleep_for", "sleep_until"];
const UNEVALUATED: &[&str] = &[
    "decltype",
    "noexcept",
    "requires_expression",
    "sizeof_expression",
    "alignof_expression",
];
/// Standard duration units and their ticks in nanoseconds. `duration` counts
/// seconds only with its default period.
const DURATIONS: &[(&str, u64)] = &[
    ("duration", 1_000_000_000),
    ("nanoseconds", 1),
    ("microseconds", 1_000),
    ("milliseconds", 1_000_000),
    ("seconds", 1_000_000_000),
    ("minutes", 60_000_000_000),
    ("hours", 3_600_000_000_000),
    ("days", 86_400_000_000_000),
    ("weeks", 604_800_000_000_000),
    ("months", 2_629_746_000_000_000),
    ("years", 31_556_952_000_000_000),
];
const LITERAL_UNITS: &[(&str, u64)] = &[
    ("h", 3_600_000_000_000),
    ("min", 60_000_000_000),
    ("s", 1_000_000_000),
    ("ms", 1_000_000),
    ("us", 1_000),
    ("ns", 1),
];
/// Moving a nonnegative clock reading back by at most 2^62 nanoseconds, about
/// 146 years, keeps the deadline arithmetic of libstdc++, libc++ and MSVC
/// within signed 64-bit nanoseconds, including libc++'s later
/// `deadline - now()`.
const NANOS_LIMIT: u64 = 1 << 62;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delay {
    Waits,
    /// At or below zero. `bounded` holds when the value is floating or its
    /// magnitude is at most `NANOS_LIMIT`, so a deadline can move by it.
    Immediate {
        bounded: bool,
    },
}

#[derive(Clone, Copy)]
enum Rep {
    /// A signed integer of at least `bits` bits counting `tick` nanoseconds,
    /// unknown for an explicit period.
    Integer {
        bits: u32,
        tick: Option<u64>,
    },
    Floating,
}

pub(super) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    let mut parts = [""; SEGMENTS];
    let (length, absolute) = segments(cx, child_by_field(n, "function")?, &mut parts)?;
    let api = parts[length - 1];
    if !matches!(api, "sleep_for" | "sleep_until") {
        return None;
    }
    let delay = only_named_child_matching(child_by_field(n, "arguments")?, |c| !c.is_extra())?;
    let at = n.start_byte();
    if cx
        .ancestors()
        .any(|node| UNEVALUATED.contains(&node.kind()))
        || !macro_free(cx, at, api)
    {
        return None;
    }
    let thread = match &parts[..length - 1] {
        ["std", "this_thread"] => absolute || !hides_global_name(cx, at, "std"),
        ["this_thread"] if !absolute => {
            std_directive_visible(cx, at) && !hides_global_name(cx, at, "this_thread")
        }
        [] if !absolute => imported_thread_api(cx, at, api),
        _ => false,
    };
    if !thread {
        return None;
    }
    let waits = if api == "sleep_for" {
        standard_delay(cx, delay, at, false).map(|delay| delay == Delay::Waits)
    } else {
        deadline_waits(cx, delay, at)
    };
    waits.unwrap_or(length > 1).then(|| pos_of(n))
}

fn macro_free(cx: &Cx<'_, '_>, at: usize, api: &str) -> bool {
    let regions = cx.file_names(FileSetKind::SleepModules, || macro_regions(cx));
    !regions.iter().any(|region| {
        (!region.starts_with("sleep_") || region.starts_with(api))
            && cx.src.substr_range(region).is_some_and(|r| r.contains(&at))
    })
}

/// Reverse source order pairs each definition with its next unconditional
/// #undef. A conditional #undef cannot prove the macro is gone.
fn macro_regions<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut regions = Vec::new();
    let Some(root) = cx.root() else {
        return regions;
    };
    let mut ends = [cx.src.len(); MACRO_NAMES.len()];
    let mut stack = vec![(root, false)];
    while let Some((node, conditional)) = stack.pop() {
        match node.kind() {
            "preproc_def" | "preproc_function_def" => {
                if let Some(name) = child_by_field(node, "name")
                    && let Some(i) = MACRO_NAMES.iter().position(|&n| n == text(cx, name))
                {
                    regions.push(slice(cx.src, name.start_byte(), ends[i]));
                }
            }
            "preproc_call" if !conditional => {
                if let Some(directive) = child_by_field(node, "directive")
                    && text(cx, directive).trim_start_matches(['#', ' ', '\t']) == "undef"
                    && let Some(arg) = first_named_child_matching(node, &["preproc_arg"])
                {
                    let name = trimmed(cx, arg)
                        .split('/')
                        .next()
                        .unwrap_or_default()
                        .trim_end();
                    if let Some(i) = MACRO_NAMES.iter().position(|&n| n == name) {
                        ends[i] = node.start_byte();
                    }
                }
            }
            _ => {
                let conditional = conditional || node.kind().starts_with("preproc_if");
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor).map(|n| (n, conditional)));
            }
        }
    }
    regions
}

/// Bare calls require a direct using in an enclosing scope. Unknown wildcard
/// imports, inherited members and competing declarations can redirect them.
fn imported_thread_api(cx: &Cx<'_, '_>, at: usize, api: &str) -> bool {
    let Some(root) = cx.root() else {
        return false;
    };
    for scope in cx.ancestors() {
        if matches!(
            scope.kind(),
            "struct_specifier" | "class_specifier" | "guarded_class"
        ) && has_child_kind(scope, "base_class_clause")
        {
            return false;
        }
        if scope.kind() == "function_definition"
            && let Some(decl) = child_by_field(scope, "declarator")
            && let Some(name) = child_by_field(unwrap(decl, CPP_DECLARATORS.wrap), "declarator")
            && name.kind() == "qualified_identifier"
        {
            return false;
        }
    }
    let mut imported = false;
    for &binding in cx.file_names(FileSetKind::SleepFunctions, || thread_bindings(cx)) {
        let Some(span) = cx.src.substr_range(binding) else {
            return false;
        };
        let Some(node) = root.named_descendant_for_byte_range(span.start, span.end) else {
            return false;
        };
        if node.kind() != "using_declaration" {
            if binding == api && competes_at(node, at) {
                return false;
            }
            continue;
        }
        if span.start >= at
            || !cx.levels.iter().any(|level| {
                level
                    .binary_search_by_key(&span.start, Node::start_byte)
                    .is_ok_and(|i| level[i] == node)
            })
        {
            continue;
        }
        let Some(path) = first_named_child_matching(node, &["qualified_identifier", "identifier"])
        else {
            return false;
        };
        let mut parts = [""; SEGMENTS];
        let Some((length, absolute)) = segments(cx, path, &mut parts) else {
            return false;
        };
        let directive = has_child_kind(node, "namespace");
        if !directive && parts[length - 1] != api {
            continue;
        }
        let target = &parts[..length - usize::from(!directive)];
        if target != ["std", "this_thread"] {
            if !directive || parts[0] != "std" {
                return false;
            }
            continue;
        }
        if !macro_free(cx, span.start, api) || (!absolute && hides_global_name(cx, at, "std")) {
            return false;
        }
        imported = true;
    }
    imported
}

fn thread_bindings<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut bindings = Vec::new();
    let Some(root) = cx.root() else {
        return bindings;
    };
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "using_declaration" => bindings.push(text(cx, node)),
            "qualified_identifier" | "preproc_def" | "preproc_function_def" => {}
            "identifier" | "field_identifier" | "type_identifier" => {
                if matches!(text(cx, node), "sleep_for" | "sleep_until")
                    && !node.parent().is_some_and(|p| p.kind() == "call_expression")
                {
                    bindings.push(text(cx, node));
                }
            }
            _ => {
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor));
            }
        }
    }
    bindings
}

fn competes_at(name: Node<'_>, at: usize) -> bool {
    let mut parameter = false;
    for scope in std::iter::successors(name.parent(), Node::parent) {
        match scope.kind() {
            "parameter_list" | "template_parameter_list" => parameter = true,
            "function_definition" | "template_declaration" if !parameter => continue,
            "field_declaration_list" => return scope.byte_range().contains(&at),
            "compound_statement"
            | "function_definition"
            | "lambda_expression"
            | "template_declaration"
            | "for_range_loop"
            | "for_statement"
            | "if_statement"
            | "while_statement"
            | "switch_statement"
            | "catch_clause" => return name.start_byte() < at && at < scope.end_byte(),
            _ => {}
        }
    }
    name.start_byte() < at
}

/// Splits `::a::b::c` into its segment names; template arguments are dropped.
fn segments<'s>(
    cx: &Cx<'_, 's>,
    mut node: Node<'_>,
    out: &mut [&'s str; SEGMENTS],
) -> Option<(usize, bool)> {
    let mut length = 0;
    let mut absolute = false;
    while node.kind() == "qualified_identifier" {
        match child_by_field(node, "scope") {
            Some(scope) => {
                *out.get_mut(length)? = segment(cx, scope)?;
                length += 1;
            }
            None if length == 0 => absolute = true,
            None => return None,
        }
        node = child_by_field(node, "name")?;
    }
    *out.get_mut(length)? = segment(cx, node)?;
    Some((length + 1, absolute))
}

fn segment<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    match node.kind() {
        "identifier" | "namespace_identifier" | "type_identifier" => Some(text(cx, node)),
        "template_type" | "template_function" => child_by_field(node, "name").map(|n| text(cx, n)),
        _ => None,
    }
}

fn signed_operand<'t>(cx: &Cx<'_, '_>, mut value: Node<'t>) -> Option<(Node<'t>, bool)> {
    let mut negative = false;
    loop {
        value = match value.kind() {
            "parenthesized_expression" => only_named_child_matching(value, |c| !c.is_extra())?,
            "unary_expression" => {
                match text(cx, child_by_field(value, "operator")?) {
                    "-" => negative = !negative,
                    "+" => {}
                    _ => return None,
                }
                child_by_field(value, "argument")?
            }
            _ => return Some((value, negative)),
        };
    }
}

/// The path after `std::chrono`, through an unshadowed `std` or a visible
/// `using namespace std` for a relative `chrono`.
fn chrono_member<'p, 's>(
    cx: &Cx<'_, '_>,
    at: usize,
    parts: &'p [&'s str],
    absolute: bool,
) -> Option<&'p [&'s str]> {
    match parts {
        ["std", "chrono", member @ ..] if absolute || !hides_global_name(cx, at, "std") => {
            Some(member)
        }
        ["chrono", member @ ..]
            if !absolute
                && std_directive_visible(cx, at)
                && !hides_global_name(cx, at, "chrono") =>
        {
            Some(member)
        }
        _ => None,
    }
}

/// None means the argument is not a standard clock's `now()`, optionally
/// moved by a proven standard duration: argument-dependent lookup can
/// nominate a different function for a bare call. Only a steady clock proves
/// that `sleep_until` finds an earlier deadline passed; a system clock can be
/// set back between the two readings.
fn deadline_waits(cx: &Cx<'_, '_>, deadline: Node<'_>, at: usize) -> Option<bool> {
    let (deadline, false) = signed_operand(cx, deadline)? else {
        return None;
    };
    let (reading, offset) = match [("+", false), ("-", true)]
        .into_iter()
        .find_map(|(operator, back)| Some((binary_operands(cx, deadline, operator)?, back)))
    {
        Some(([reading, offset], back)) => (reading, Some(standard_delay(cx, offset, at, back)?)),
        None => (deadline, None),
    };
    let (reading, false) = signed_operand(cx, reading)? else {
        return None;
    };
    let mut parts = [""; SEGMENTS];
    let (length, absolute) = segments(cx, child_by_field(reading, "function")?, &mut parts)?;
    let [clock, "now"] = chrono_member(cx, at, &parts[..length], absolute)? else {
        return None;
    };
    if !matches!(
        *clock,
        "steady_clock" | "system_clock" | "high_resolution_clock"
    ) {
        return None;
    }
    let passed = *clock == "steady_clock"
        && offset.is_none_or(|delay| delay == Delay::Immediate { bounded: true });
    Some(!passed)
}

/// None means the argument is not a proven standard duration. For a known
/// duration only a literal at or below zero proves an immediate return; a
/// duration literal is nonnegative, so only its negation does. `negated` adds
/// one negation, as subtracting the duration does.
fn standard_delay(cx: &Cx<'_, '_>, delay: Node<'_>, at: usize, negated: bool) -> Option<Delay> {
    let (delay, outer) = signed_operand(cx, delay)?;
    let negated = negated != outer;
    let (path, args) = match delay.kind() {
        "compound_literal_expression" => ("type", "value"),
        "call_expression" => ("function", "arguments"),
        "user_defined_literal" => {
            let suffix = text(cx, first_named_child_matching(delay, &["literal_suffix"])?);
            let raw = text(cx, first_named_child_matching(delay, &["number_literal"])?);
            let &(_, tick) = LITERAL_UNITS.iter().find(|&&(unit, _)| unit == suffix)?;
            return Some(if zero_number(raw) {
                Delay::Immediate { bounded: true }
            } else if negated {
                let (radix, digits, floating) = significand(raw);
                Delay::Immediate {
                    bounded: floating
                        || magnitude(radix, digits).is_some_and(|n| within_limit(n, tick)),
                }
            } else {
                Delay::Waits
            });
        }
        _ => return None,
    };
    let path = child_by_field(delay, path)?;
    let mut parts = [""; SEGMENTS];
    let (length, absolute) = segments(cx, path, &mut parts)?;
    let (unit, zero_factory) = match chrono_member(cx, at, &parts[..length], absolute)? {
        [unit] => (*unit, false),
        [unit, "zero"] => (*unit, true),
        _ => return None,
    };
    let &(_, tick) = DURATIONS.iter().find(|&&(name, _)| name == unit)?;
    let args = child_by_field(delay, args)?;
    let mut cursor = args.walk();
    let mut values = args.named_children(&mut cursor).filter(|c| !c.is_extra());
    let Some(value) = values.next() else {
        return (!zero_factory || delay.kind() == "call_expression")
            .then_some(Delay::Immediate { bounded: true });
    };
    if zero_factory || values.next().is_some() {
        return None;
    }
    let literal = signed_operand(cx, value)
        .filter(|(n, _)| n.kind() == "number_literal")
        .map(|(n, negative)| (text(cx, n), negative));
    if literal.is_some_and(|(raw, _)| zero_number(raw)) {
        return Some(Delay::Immediate { bounded: true });
    }
    let rep = representation(cx, unit, tick, path)?;
    Some(match literal {
        Some((raw, negative)) if negative != negated && !(negative && raw.contains(['u', 'U'])) => {
            negated_literal(raw, rep)
        }
        _ => Delay::Waits,
    })
}

/// Named units count signed 64-bit ticks; `duration<Rep>` needs a recognized
/// signed or floating `Rep`.
fn representation(cx: &Cx<'_, '_>, unit: &str, tick: u64, mut path: Node<'_>) -> Option<Rep> {
    if unit != "duration" {
        return Some(Rep::Integer {
            bits: i64::BITS,
            tick: Some(tick),
        });
    }
    while path.kind() == "qualified_identifier" {
        path = child_by_field(path, "name")?;
    }
    let args = child_by_field(path, "arguments")?;
    let mut cursor = args.walk();
    let mut params = args.named_children(&mut cursor).filter(|c| !c.is_extra());
    let rep = params
        .next()
        .filter(|rep| rep.kind() == "type_descriptor")?;
    let tick = params.next().is_none().then_some(tick);
    match trimmed(cx, rep) {
        "int" | "signed" | "signed int" | "long" | "long int" => Some(Rep::Integer {
            bits: i32::BITS,
            tick,
        }),
        "long long" | "long long int" => Some(Rep::Integer {
            bits: i64::BITS,
            tick,
        }),
        "float" | "double" | "long double" => Some(Rep::Floating),
        _ => None,
    }
}

/// A nonzero literal under one effective negation stays negative when it is
/// floating or when its signed type holds the magnitude. A nondecimal literal
/// can select unsigned int even without a `u` suffix.
fn negated_literal(raw: &str, rep: Rep) -> Delay {
    let (radix, digits, floating) = significand(raw);
    if floating {
        return Delay::Immediate { bounded: true };
    }
    let Some(count) = magnitude(radix, digits) else {
        return Delay::Waits;
    };
    let (bits, bounded) = match rep {
        Rep::Integer { bits, tick } => (bits, tick.is_some_and(|tick| within_limit(count, tick))),
        Rep::Floating => (i64::BITS, true),
    };
    let wide = bits == i64::BITS && (radix == 10 || raw.ends_with("ll") || raw.ends_with("LL"));
    if i32::try_from(count).is_ok() || (wide && i64::try_from(count).is_ok()) {
        Delay::Immediate { bounded }
    } else {
        Delay::Waits
    }
}

fn within_limit(count: u64, tick: u64) -> bool {
    count
        .checked_mul(tick)
        .is_some_and(|nanos| nanos <= NANOS_LIMIT)
}

/// The radix and significand digits of a number literal, without its prefix,
/// exponent or suffix, and whether it is floating. Digit separators and the
/// radix point stay in the digits.
fn significand(raw: &str) -> (u32, &str, bool) {
    let (radix, body, floating) = match raw.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &raw[2..], raw.contains(['p', 'P'])),
        [b'0', b'b' | b'B', ..] => (2, &raw[2..], false),
        _ if raw.contains(['.', 'e', 'E']) => (10, raw, true),
        [b'0', ..] => (8, raw, false),
        _ => (10, raw, false),
    };
    let end = body
        .find(|c: char| !(c.is_digit(radix) || matches!(c, '\'' | '.')))
        .unwrap_or(body.len());
    (radix, &body[..end], floating)
}

fn magnitude(radix: u32, digits: &str) -> Option<u64> {
    digits
        .chars()
        .filter(|&c| c != '\'')
        .try_fold(0u64, |n, c| {
            n.checked_mul(u64::from(radix))?
                .checked_add(u64::from(c.to_digit(radix)?))
        })
}

fn zero_number(raw: &str) -> bool {
    let (_, digits, _) = significand(raw);
    digits.contains('0') && digits.bytes().all(|b| matches!(b, b'0' | b'\'' | b'.'))
}
