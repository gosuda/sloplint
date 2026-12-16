// Copyright (c) Microsoft Corporation. All rights reserved.
// Licensed under the MIT License. See the LICENSE file in the project root for full license information.

#include "tree_sitter/parser.h"
#include "tree_sitter/alloc.h"
#include <string.h>
#include <wctype.h>

enum TOKEN_TYPE {
    STATEMENT_TERMINATOR,
    BARE_DASHES,
    METHOD_BLOCK_HEAD,
    LOOSE_DOLLAR,
    HERE_STRING_NEWLINE,
    ELSE_BRANCH,
    ELSEIF_BRANCH,
    COMMENTED_ARGUMENT,
    COMMENTED_REDIRECT,
    COMMAND_LIST_GAP,
    ENTER_INTERPOLATION,
    LEAVE_INTERPOLATION,
    INTERPOLATION_QUOTE,
    DOUBLED_INTERPOLATION_OPEN,
    DOUBLED_INTERPOLATION_CLOSE,
    DASH_COMMAND_NAME,
    DASH_COLON_NAME,
    OPTION_HEAD,
    DECIMAL_POINT_NUMBER
};

/* --- API --- */

void *tree_sitter_powershell_external_scanner_create();

void tree_sitter_powershell_external_scanner_destroy(void *p);

unsigned tree_sitter_powershell_external_scanner_serialize(void *payload, char *buffer);

void tree_sitter_powershell_external_scanner_deserialize(void *payload, const char *buffer, unsigned length);

bool tree_sitter_powershell_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols);

/* --- Internal Functions --- */

static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

// Match PowerShell CharExtensions.IsWhitespace without depending on the C locale.
// CR and LF are statement boundaries and are handled separately.
static bool is_powershell_space(int32_t c)
{
    return c == ' ' || c == '\t' || c == '\v' || c == '\f' ||
        c == 0x0085 || c == 0x00A0 || c == 0x1680 ||
        (c >= 0x2000 && c <= 0x200A) || c == 0x2028 ||
        c == 0x2029 || c == 0x202F || c == 0x205F || c == 0x3000;
}

// Native keyword lookup occurs only after the complete generic token.
// Punctuation such as '.', '/', '#', quotes and format marks stays in the word.
static bool ends_powershell_word(int32_t c)
{
    return c == 0 || is_powershell_space(c) || c == '\r' || c == '\n' ||
        c == '&' || c == '(' || c == ')' || c == ',' || c == ';' ||
        c == '{' || c == '|' || c == '}';
}

// Consume lookahead only. The callback owns the zero-width token's mark_end.
static bool scan_conditional_branch(TSLexer *lexer, const bool *valid_symbols)
{
    static const char word[] = "else";
    for (int i = 0; word[i] != 0; i++) {
        int32_t c = lexer->lookahead;
        if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
        if (c != word[i]) return false;
        skip(lexer);
    }
    enum TOKEN_TYPE symbol = ELSE_BRANCH;
    if (lexer->lookahead == 'i' || lexer->lookahead == 'I') {
        skip(lexer);
        if (lexer->lookahead != 'f' && lexer->lookahead != 'F') return false;
        skip(lexer);
        symbol = ELSEIF_BRANCH;
    }
    if (!valid_symbols[symbol] || !ends_powershell_word(lexer->lookahead)) return false;
    lexer->result_symbol = symbol;
    return true;
}

// This prefix selects only the existing named-parameter and dash-format
// word paths. Bare dashes and negative expressions keep their normal grammar.
// Failure returns from the callback; no later probe reuses this cursor.
static bool scan_commented_argument(TSLexer *lexer)
{
    unsigned dashes = 0;
    while (lexer->lookahead == '-') {
        ++dashes;
        skip(lexer);
    }
    int32_t c = lexer->lookahead;
    // PARAMETER_WORD can use an extra dash as its mandatory first atom.
    // Bare '-' and '--' remain owned by their existing external token.
    bool named = dashes >= 3 || (dashes >= 2 && c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
        c == '_' || c == '?' || c == 0x200B || c == 0xFEFF || c == 0x2060;
    if (!named && c == '`') {
        skip(lexer);
        c = lexer->lookahead;
        named = c != 0 && c != '\r' && c != '\n';
    }
    if (!named) return false;
    lexer->result_symbol = COMMENTED_ARGUMENT;
    return true;
}

// PARAMETER_WORD uses ASCII name atoms and complete backtick escapes.
static bool is_parameter_name_character(int32_t c)
{
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
        (c >= '0' && c <= '9') || c == '_' || c == '?' || c == '-';
}

static bool skip_parameter_escape(TSLexer *lexer)
{
    skip(lexer);
    int32_t escaped = lexer->lookahead;
    if (escaped == 0 || escaped == '\r' || escaped == '\n') return false;
    skip(lexer);
    if (escaped != 'u' || lexer->lookahead != '{') return true;
    skip(lexer);
    unsigned value = 0;
    unsigned digits = 0;
    for (;;) {
        int32_t c = lexer->lookahead;
        unsigned digit;
        if (c >= '0' && c <= '9') digit = (unsigned)(c - '0');
        else if (c >= 'a' && c <= 'f') digit = (unsigned)(c - 'a') + 10;
        else if (c >= 'A' && c <= 'F') digit = (unsigned)(c - 'A') + 10;
        else break;
        if (digits == 6) return false;
        value = value * 16 + digit;
        ++digits;
        skip(lexer);
    }
    if (digits == 0 || value > 0x10FFFF || lexer->lookahead != '}') return false;
    skip(lexer);
    return true;
}

// Only the existing attached-value word alternative needs this redirect guard.
// Plain parameters and the dedicated format-mark words keep their own paths.
static bool scan_commented_redirect(TSLexer *lexer)
{
    unsigned dashes = 0;
    while (lexer->lookahead == '-') {
        ++dashes;
        skip(lexer);
    }
    int32_t c = lexer->lookahead;
    if (c == 0x200B || c == 0xFEFF || c == 0x2060) return false;
    if (dashes < 2) {
        if (c == '`') {
            if (!skip_parameter_escape(lexer)) return false;
        } else {
            if (!is_parameter_name_character(c) || (c >= '0' && c <= '9')) return false;
            skip(lexer);
        }
    }
    while (is_parameter_name_character(lexer->lookahead) || lexer->lookahead == '`') {
        if (lexer->lookahead == '`') {
            if (!skip_parameter_escape(lexer)) return false;
        } else {
            skip(lexer);
        }
    }
    c = lexer->lookahead;
    if (c == 0 || is_powershell_space(c) || c == '\r' || c == '\n' ||
        c == ':' || c == '<' || c == '>' || c == '&' || c == '(' ||
        c == ')' || c == '{' || c == '}' || c == '|' || c == ';' ||
        c == ',' || c == '"' || c == '\'' || c == '$' || c == '@' || c == '[') return false;
    lexer->result_symbol = COMMENTED_REDIRECT;
    return true;
}

static bool scan_statement_terminator(TSLexer *lexer, const bool *valid_symbols, bool comment_at_entry)
{
    bool terminator_valid = valid_symbols[STATEMENT_TERMINATOR];
    bool branch_valid = valid_symbols[ELSE_BRANCH] || valid_symbols[ELSEIF_BRANCH];
    bool commented_argument_valid = comment_at_entry && valid_symbols[COMMENTED_ARGUMENT];
    bool commented_redirect_valid = comment_at_entry && valid_symbols[COMMENTED_REDIRECT];
    bool list_gap_valid = valid_symbols[COMMAND_LIST_GAP];
    if (!terminator_valid && !branch_valid && !commented_argument_valid && !commented_redirect_valid && !list_gap_valid) return false;
    lexer->result_symbol = STATEMENT_TERMINATOR;
    // Comments and whitespace are lookahead; the callback marked the empty token.
    bool saw_newline = false;
    bool pipe_continuation_blocked = false;
    bool line_has_comment = false;
    bool block_comment_seen = false;
    bool separator_after_comment = false;
    for (;;) {
        int32_t c = lexer->lookahead;
        if (c == 0 || c == '}' || c == ';' || c == ')') return terminator_valid;
        if (c == '\r' || c == '\n') {
            pipe_continuation_blocked = pipe_continuation_blocked || (saw_newline && !line_has_comment);
            saw_newline = true;
            line_has_comment = false;
            skip(lexer);
            if (c == '\r' && lexer->lookahead == '\n') skip(lexer);
            continue;
        }
        if (is_powershell_space(c)) {
            if (block_comment_seen) separator_after_comment = true;
            skip(lexer);
            continue;
        }
        if (c == '#') {
            line_has_comment = true;
            while (lexer->lookahead != 0 && lexer->lookahead != '\r' &&
                   lexer->lookahead != '\n') skip(lexer);
            continue;
        }
        if (c == '<') {
            skip(lexer);
            if (lexer->lookahead != '#') return terminator_valid && saw_newline;
            line_has_comment = true;
            // A later explicit separator keeps the earlier comments in its gap.
            // Defer the guard until the last adjacent block-comment group.
            if (separator_after_comment) {
                commented_argument_valid = false;
                commented_redirect_valid = false;
            }
            block_comment_seen = true;
            separator_after_comment = false;
            skip(lexer);
            // PowerShell block comments end at the first #>, without nesting.
            while (lexer->lookahead != 0) {
                if (lexer->lookahead == '#') {
                    skip(lexer);
                    if (lexer->lookahead == '>') {
                        skip(lexer);
                        break;
                    }
                } else {
                    skip(lexer);
                }
            }
            continue;
        }
        if (c == '`') {
            // A later escape blocks a leading pipe, without hiding branch lookahead.
            pipe_continuation_blocked = pipe_continuation_blocked || saw_newline;
            skip(lexer);
            if (lexer->lookahead == '\r') {
                skip(lexer);
                if (lexer->lookahead == '\n') skip(lexer);
            } else if (lexer->lookahead == '\n') {
                skip(lexer);
            } else {
                return terminator_valid && saw_newline;
            }
            continue;
        }
        if (list_gap_valid && !saw_newline && c == ',') {
            lexer->result_symbol = COMMAND_LIST_GAP;
            return true;
        }
        if (!saw_newline && c == '-') {
            if (commented_redirect_valid) return scan_commented_redirect(lexer);
            if (commented_argument_valid) return scan_commented_argument(lexer);
        }
        if (branch_valid && scan_conditional_branch(lexer, valid_symbols)) return true;
        if (!terminator_valid || !saw_newline) return false;
        return c != '|' || pipe_continuation_blocked;
    }
}

// A bare `-` or `--` argument: `--` ends option parsing for a native command
// (`git log -- path`, `cargo test -- --nocapture`) and `-` names stdin
// (`tar -xf -`). `--` is also the decrement operator and `-` the unary minus,
// so the lexer cannot tell them apart by length or precedence: the token is
// recognised only when the dashes are followed by whitespace, `(` or `{`,
// a command separator, or the end of the command.
// Use the native whitespace set on both sides; format marks remain word text.
static bool scan_bare_dashes(TSLexer *lexer, const bool *valid_symbols)
{
    if (!valid_symbols[BARE_DASHES]) return false;

    if (lexer->lookahead != '-') return false;
    lexer->advance(lexer, false);
    if (lexer->lookahead == '-') {
        lexer->advance(lexer, false);
        if (valid_symbols[OPTION_HEAD] && iswalpha(lexer->lookahead)) {
            while (is_parameter_name_character(lexer->lookahead)) lexer->advance(lexer, false);
            if (lexer->lookahead != '$') return false;
            lexer->mark_end(lexer);
            lexer->advance(lexer, false);
            lexer->result_symbol = OPTION_HEAD;
            return lexer->lookahead == '(';
        }
    }
    lexer->mark_end(lexer);

    if (is_powershell_space(lexer->lookahead)) {
        lexer->result_symbol = BARE_DASHES;
        return true;
    }
    switch (lexer->lookahead) {
        case 0:
        case '\r':
        case '\n':
        case ';':
        case '|':
        case '&':
        case '(':
        case ')':
        case '{':
        case '}':
            lexer->result_symbol = BARE_DASHES;
            return true;
        default:
            return false;
    }
}

/* --- API Implementation --- */

// sloplint: `.Name` or `::Name` when `{` follows the name at once, as in
// $a.Where{ $_ }. The token ends before the brace. Anything else is left to
// the internal lexer, which re-reads the input from the start.
static bool scan_method_block_head(TSLexer *lexer)
{
    if (lexer->lookahead == ':') {
        lexer->advance(lexer, false);
        if (lexer->lookahead != ':') return false;
        lexer->advance(lexer, false);
    } else if (lexer->lookahead == '.') {
        lexer->advance(lexer, false);
    } else {
        return false;
    }
    while (lexer->lookahead == '\r' || lexer->lookahead == '\n' || is_powershell_space(lexer->lookahead)) {
        lexer->advance(lexer, false);
    }
    if (!(iswalpha(lexer->lookahead) || lexer->lookahead == '_')) return false;
    while (iswalnum(lexer->lookahead) || lexer->lookahead == '_') {
        lexer->advance(lexer, false);
    }
    if (lexer->lookahead != '{') return false;
    lexer->mark_end(lexer);
    lexer->result_symbol = METHOD_BLOCK_HEAD;
    return true;
}
// sloplint: a lone `$` inside an expandable string, when it does not open
// `${`, `$(` or a variable. The internal lexer cannot express `$` not
// followed by `{` (no lookahead), so an external token covers the lone case.
// `${name` without `}` and `${}` then have no valid token and raise an error
// as PowerShell does. Variables and sub-expressions stay with the internal
// lexer. A plain dollar before whitespace, a backslash or a backtick ends
// here, leaving the following here-string closing newline untouched.
static bool scan_loose_dollar(TSLexer *lexer, const bool *valid_symbols)
{
    if (!valid_symbols[LOOSE_DOLLAR]) return false;
    if (lexer->lookahead != '$') return false;
    lexer->advance(lexer, false);
    int32_t next = lexer->lookahead;
    if (next == '{' || next == '(') return false;
    if (next == '$' || next == '^' || next == '?') return false;
    if (iswalnum(next) || next == '_') return false;
    lexer->mark_end(lexer);
    lexer->result_symbol = LOOSE_DOLLAR;
    return true;
}

// sloplint: only separate a here-string line break when the next line
// starts interpolation. Never take the closing delimiter's line break.
static bool scan_here_string_newline(TSLexer *lexer)
{
    bool saw_newline = false;
    while (lexer->lookahead == '\r' || lexer->lookahead == '\n') {
        if (lexer->lookahead == '\r') {
            lexer->advance(lexer, false);
            if (lexer->lookahead != '\n') return false;
        }
        lexer->advance(lexer, false);
        saw_newline = true;
    }
    if (!saw_newline || lexer->lookahead != '$') return false;
    lexer->mark_end(lexer);
    lexer->result_symbol = HERE_STRING_NEWLINE;
    return true;
}

static bool scan_interpolation_quote(TSLexer *lexer)
{
    for (;;) {
        while (is_powershell_space(lexer->lookahead) || lexer->lookahead == '\r' || lexer->lookahead == '\n') skip(lexer);
        if (lexer->lookahead != '`') return false;
        lexer->advance(lexer, false);
        if (lexer->lookahead == '"') break;
        if (lexer->lookahead == '\r') skip(lexer);
        if (lexer->lookahead != '\n') return false;
        skip(lexer);
    }
    lexer->advance(lexer, false);
    lexer->mark_end(lexer);
    lexer->result_symbol = INTERPOLATION_QUOTE;
    return true;
}

static bool command_letter(int32_t ch)
{
    return (ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z');
}

static void consume_letters(TSLexer *lexer, char *text, size_t capacity)
{
    size_t used = 0;
    while (command_letter(lexer->lookahead)) {
        if (used + 1 < capacity) text[used++] = (char)(lexer->lookahead | 32);
        lexer->advance(lexer, false);
    }
    text[used] = 0;
}

static bool number_suffix(const char *suffix)
{
    if (*suffix == 'u') {
        suffix++;
        if (*suffix == 'l' || *suffix == 'y' || *suffix == 's') suffix++;
    } else if (*suffix && strchr("ldnsy", *suffix)) {
        suffix++;
    }
    return !*suffix || (strchr("kmgtp", *suffix) && suffix[1] == 'b' && !suffix[2]);
}

static bool decimal_digit(int32_t ch)
{
    return ch >= '0' && ch <= '9';
}

static bool trailing_number_word(TSLexer *lexer)
{
    char suffix[6];
    consume_letters(lexer, suffix, sizeof(suffix));
    int32_t ch = lexer->lookahead;
    return !number_suffix(suffix) || decimal_digit(ch) || ch == '_' || ch == '?' || ch == '$';
}

static bool radix_command_word(TSLexer *lexer, int32_t base)
{
    lexer->advance(lexer, false);
    while (base == 16 ? iswxdigit(lexer->lookahead) : lexer->lookahead == '0' || lexer->lookahead == '1') {
        lexer->advance(lexer, false);
    }
    return trailing_number_word(lexer);
}

static void consume_digits(TSLexer *lexer)
{
    while (decimal_digit(lexer->lookahead)) lexer->advance(lexer, false);
}

static bool scan_decimal_point(TSLexer *lexer)
{
    consume_digits(lexer);
    if (lexer->lookahead != '.') return false;
    lexer->advance(lexer, false);
    int32_t ch = lexer->lookahead;
    if (!ends_powershell_word(ch) && ch != '+' && ch != '-' && ch != '*' && ch != '/') return false;
    lexer->mark_end(lexer);
    lexer->result_symbol = DECIMAL_POINT_NUMBER;
    return true;
}

static bool decimal_command_word(TSLexer *lexer)
{
    consume_digits(lexer);
    if (lexer->lookahead == '.') {
        lexer->advance(lexer, false);
        consume_digits(lexer);
    }
    if (lexer->lookahead == 'e' || lexer->lookahead == 'E') {
        lexer->advance(lexer, false);
        if (lexer->lookahead == '-' || lexer->lookahead == '+') lexer->advance(lexer, false);
        if (!decimal_digit(lexer->lookahead)) return true;
        consume_digits(lexer);
    }
    return trailing_number_word(lexer);
}

static bool numeric_command_word(TSLexer *lexer)
{
    bool leading_zero = lexer->lookahead == '0';
    lexer->advance(lexer, false);
    if (leading_zero) {
        if (lexer->lookahead == 'x' || lexer->lookahead == 'X') return radix_command_word(lexer, 16);
        if (lexer->lookahead == 'b' || lexer->lookahead == 'B') return radix_command_word(lexer, 2);
    }
    return decimal_command_word(lexer);
}

static bool named_command_word(TSLexer *lexer)
{
    if (!command_letter(lexer->lookahead)) return false;
    char word[8];
    consume_letters(lexer, word, sizeof(word));
    const char *const unary[] = {"not", "bnot", "split", "isplit", "csplit", "join"};
    for (size_t i = 0; i < sizeof(unary) / sizeof(unary[0]); i++) {
        if (strcmp(word, unary[i]) == 0) return false;
    }
    return true;
}

static bool scan_dash_name(TSLexer *lexer)
{
    lexer->advance(lexer, false);
    bool number = decimal_digit(lexer->lookahead);
    if (!(number ? numeric_command_word(lexer) : named_command_word(lexer))) return false;
    while (is_parameter_name_character(lexer->lookahead) || lexer->lookahead == '$' ||
           (number && lexer->lookahead == '.')) {
        lexer->advance(lexer, false);
    }
    lexer->result_symbol = DASH_COMMAND_NAME;
    if (lexer->lookahead == ':') {
        lexer->advance(lexer, false);
        lexer->result_symbol = DASH_COLON_NAME;
    }
    lexer->mark_end(lexer);
    return true;
}

static bool scan_doubled_interpolation_quote(TSLexer *lexer, const bool *valid_symbols, uint32_t *depth)
{
    if (!depth || *depth == 0) return false;
    if (lexer->lookahead != '"') return false;
    lexer->advance(lexer, false);
    if (lexer->lookahead != '"') return false;
    lexer->advance(lexer, false);
    if (valid_symbols[DOUBLED_INTERPOLATION_OPEN]) {
        lexer->mark_end(lexer);
        lexer->result_symbol = DOUBLED_INTERPOLATION_OPEN;
        return true;
    }
    int32_t c = lexer->lookahead;
    if (c == 0 || is_powershell_space(c) || c == '\r' || c == '\n' ||
        c == '}' || c == ')' || c == ';' || c == ',' || c == ']' || c == '|') {
        lexer->mark_end(lexer);
        lexer->result_symbol = DOUBLED_INTERPOLATION_CLOSE;
        return true;
    }
    return false;
}

bool tree_sitter_powershell_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols)
{
    uint32_t *depth = payload;
    bool recovering = valid_symbols[ENTER_INTERPOLATION] && valid_symbols[LEAVE_INTERPOLATION];
    if (!recovering && (valid_symbols[ENTER_INTERPOLATION] || valid_symbols[LEAVE_INTERPOLATION])) {
        if (!depth) return false;
        if (valid_symbols[ENTER_INTERPOLATION]) {
            if (*depth == UINT32_MAX) return false;
            ++*depth;
            lexer->result_symbol = ENTER_INTERPOLATION;
        } else {
            if (*depth == 0) return false;
            --*depth;
            lexer->result_symbol = LEAVE_INTERPOLATION;
        }
        lexer->mark_end(lexer);
        return true;
    }
    if (valid_symbols[HERE_STRING_NEWLINE] &&
        (lexer->lookahead == '\r' || lexer->lookahead == '\n')) {
        return scan_here_string_newline(lexer);
    }
    if (valid_symbols[METHOD_BLOCK_HEAD] &&
        (lexer->lookahead == '.' || lexer->lookahead == ':')) {
        return scan_method_block_head(lexer);
    }
    if (valid_symbols[LOOSE_DOLLAR] && lexer->lookahead == '$') {
        return scan_loose_dollar(lexer, valid_symbols);
    }
    // Keep empty boundary tokens at callback entry, before shared lookahead.
    bool comment_at_entry = lexer->lookahead == '<';
    lexer->mark_end(lexer);
    while (is_powershell_space(lexer->lookahead)) skip(lexer);
    if ((valid_symbols[DOUBLED_INTERPOLATION_OPEN] || valid_symbols[DOUBLED_INTERPOLATION_CLOSE]) &&
        !recovering && lexer->lookahead == '"') {
        return scan_doubled_interpolation_quote(lexer, valid_symbols, depth);
    }
    if (valid_symbols[INTERPOLATION_QUOTE] && !recovering && depth && *depth != 0) {
        bool continued_argument = !valid_symbols[STATEMENT_TERMINATOR] && !valid_symbols[LOOSE_DOLLAR] &&
            (lexer->lookahead == '\r' || lexer->lookahead == '\n');
        if (lexer->lookahead == '`' || continued_argument) return scan_interpolation_quote(lexer);
    }
    // A failed consuming probe must return to tree-sitter before another probe.
    if (!recovering && valid_symbols[DASH_COMMAND_NAME] && !valid_symbols[BARE_DASHES]) {
        if (!valid_symbols[STATEMENT_TERMINATOR]) {
            while (lexer->lookahead == '\n' || lexer->lookahead == '\r' ||
                   is_powershell_space(lexer->lookahead)) skip(lexer);
        }
        if (lexer->lookahead == '-') return scan_dash_name(lexer);
    }
    if (!recovering && valid_symbols[DECIMAL_POINT_NUMBER] && decimal_digit(lexer->lookahead)) {
        return scan_decimal_point(lexer);
    }
    if (valid_symbols[BARE_DASHES] && lexer->lookahead == '-') {
        return scan_bare_dashes(lexer, valid_symbols);
    }
    return scan_statement_terminator(lexer, valid_symbols, comment_at_entry);
}

void *tree_sitter_powershell_external_scanner_create()
{
    return ts_calloc(1, sizeof(uint32_t));
}

void tree_sitter_powershell_external_scanner_destroy(void *payload)
{
    ts_free(payload);
}

unsigned tree_sitter_powershell_external_scanner_serialize(void *payload, char *buffer)
{
    if (!payload || *(uint32_t *)payload == 0) return 0;
    memcpy(buffer, payload, sizeof(uint32_t));
    return sizeof(uint32_t);
}

void tree_sitter_powershell_external_scanner_deserialize(void *payload, const char *buffer, unsigned length)
{
    if (!payload) return;
    if (length == sizeof(uint32_t)) memcpy(payload, buffer, length);
    else *(uint32_t *)payload = 0;
}
