// Copyright (c) Microsoft Corporation. All rights reserved.
// Licensed under the MIT License. See the LICENSE file in the project root for full license information.

#include "tree_sitter/parser.h"
#include "tree_sitter/alloc.h"
#include <string.h>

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

// PowerShell method names use Unicode letters and decimal digits in the UTF-16
// basic multilingual plane. libc wide-character classification is locale- and
// platform-dependent; Windows does not classify the same BMP codepoints as
// Linux in the default locale. These ranges mirror the generated simple-name
// tables (Unicode letters and decimal digits, without the parser's identifier
// underscore) so the scanner is deterministic on every host.
static const TSCharacterRange powershell_utf16_letter_ranges[] = {
  {'A', 'Z'}, {'a', 'z'}, {0xaa, 0xaa}, {0xb5, 0xb5}, {0xba, 0xba}, {0xc0, 0xd6}, {0xd8, 0xf6},
  {0xf8, 0x2c1}, {0x2c6, 0x2d1}, {0x2e0, 0x2e4}, {0x2ec, 0x2ec}, {0x2ee, 0x2ee}, {0x370, 0x374}, {0x376, 0x377}, {0x37a, 0x37d},
  {0x37f, 0x37f}, {0x386, 0x386}, {0x388, 0x38a}, {0x38c, 0x38c}, {0x38e, 0x3a1}, {0x3a3, 0x3f5}, {0x3f7, 0x481}, {0x48a, 0x52f},
  {0x531, 0x556}, {0x559, 0x559}, {0x560, 0x588}, {0x5d0, 0x5ea}, {0x5ef, 0x5f2}, {0x620, 0x64a}, {0x66e, 0x66f}, {0x671, 0x6d3},
  {0x6d5, 0x6d5}, {0x6e5, 0x6e6}, {0x6ee, 0x6ef}, {0x6fa, 0x6fc}, {0x6ff, 0x6ff}, {0x710, 0x710}, {0x712, 0x72f}, {0x74d, 0x7a5},
  {0x7b1, 0x7b1}, {0x7ca, 0x7ea}, {0x7f4, 0x7f5}, {0x7fa, 0x7fa}, {0x800, 0x815}, {0x81a, 0x81a}, {0x824, 0x824}, {0x828, 0x828},
  {0x840, 0x858}, {0x860, 0x86a}, {0x870, 0x887}, {0x889, 0x88e}, {0x8a0, 0x8c9}, {0x904, 0x939}, {0x93d, 0x93d}, {0x950, 0x950},
  {0x958, 0x961}, {0x971, 0x980}, {0x985, 0x98c}, {0x98f, 0x990}, {0x993, 0x9a8}, {0x9aa, 0x9b0}, {0x9b2, 0x9b2}, {0x9b6, 0x9b9},
  {0x9bd, 0x9bd}, {0x9ce, 0x9ce}, {0x9dc, 0x9dd}, {0x9df, 0x9e1}, {0x9f0, 0x9f1}, {0x9fc, 0x9fc}, {0xa05, 0xa0a}, {0xa0f, 0xa10},
  {0xa13, 0xa28}, {0xa2a, 0xa30}, {0xa32, 0xa33}, {0xa35, 0xa36}, {0xa38, 0xa39}, {0xa59, 0xa5c}, {0xa5e, 0xa5e}, {0xa72, 0xa74},
  {0xa85, 0xa8d}, {0xa8f, 0xa91}, {0xa93, 0xaa8}, {0xaaa, 0xab0}, {0xab2, 0xab3}, {0xab5, 0xab9}, {0xabd, 0xabd}, {0xad0, 0xad0},
  {0xae0, 0xae1}, {0xaf9, 0xaf9}, {0xb05, 0xb0c}, {0xb0f, 0xb10}, {0xb13, 0xb28}, {0xb2a, 0xb30}, {0xb32, 0xb33}, {0xb35, 0xb39},
  {0xb3d, 0xb3d}, {0xb5c, 0xb5d}, {0xb5f, 0xb61}, {0xb71, 0xb71}, {0xb83, 0xb83}, {0xb85, 0xb8a}, {0xb8e, 0xb90}, {0xb92, 0xb95},
  {0xb99, 0xb9a}, {0xb9c, 0xb9c}, {0xb9e, 0xb9f}, {0xba3, 0xba4}, {0xba8, 0xbaa}, {0xbae, 0xbb9}, {0xbd0, 0xbd0}, {0xc05, 0xc0c},
  {0xc0e, 0xc10}, {0xc12, 0xc28}, {0xc2a, 0xc39}, {0xc3d, 0xc3d}, {0xc58, 0xc5a}, {0xc5d, 0xc5d}, {0xc60, 0xc61}, {0xc80, 0xc80},
  {0xc85, 0xc8c}, {0xc8e, 0xc90}, {0xc92, 0xca8}, {0xcaa, 0xcb3}, {0xcb5, 0xcb9}, {0xcbd, 0xcbd}, {0xcdd, 0xcde}, {0xce0, 0xce1},
  {0xcf1, 0xcf2}, {0xd04, 0xd0c}, {0xd0e, 0xd10}, {0xd12, 0xd3a}, {0xd3d, 0xd3d}, {0xd4e, 0xd4e}, {0xd54, 0xd56}, {0xd5f, 0xd61},
  {0xd7a, 0xd7f}, {0xd85, 0xd96}, {0xd9a, 0xdb1}, {0xdb3, 0xdbb}, {0xdbd, 0xdbd}, {0xdc0, 0xdc6}, {0xe01, 0xe30}, {0xe32, 0xe33},
  {0xe40, 0xe46}, {0xe81, 0xe82}, {0xe84, 0xe84}, {0xe86, 0xe8a}, {0xe8c, 0xea3}, {0xea5, 0xea5}, {0xea7, 0xeb0}, {0xeb2, 0xeb3},
  {0xebd, 0xebd}, {0xec0, 0xec4}, {0xec6, 0xec6}, {0xedc, 0xedf}, {0xf00, 0xf00}, {0xf40, 0xf47}, {0xf49, 0xf6c}, {0xf88, 0xf8c},
  {0x1000, 0x102a}, {0x103f, 0x103f}, {0x1050, 0x1055}, {0x105a, 0x105d}, {0x1061, 0x1061}, {0x1065, 0x1066}, {0x106e, 0x1070}, {0x1075, 0x1081},
  {0x108e, 0x108e}, {0x10a0, 0x10c5}, {0x10c7, 0x10c7}, {0x10cd, 0x10cd}, {0x10d0, 0x10fa}, {0x10fc, 0x1248}, {0x124a, 0x124d}, {0x1250, 0x1256},
  {0x1258, 0x1258}, {0x125a, 0x125d}, {0x1260, 0x1288}, {0x128a, 0x128d}, {0x1290, 0x12b0}, {0x12b2, 0x12b5}, {0x12b8, 0x12be}, {0x12c0, 0x12c0},
  {0x12c2, 0x12c5}, {0x12c8, 0x12d6}, {0x12d8, 0x1310}, {0x1312, 0x1315}, {0x1318, 0x135a}, {0x1380, 0x138f}, {0x13a0, 0x13f5}, {0x13f8, 0x13fd},
  {0x1401, 0x166c}, {0x166f, 0x167f}, {0x1681, 0x169a}, {0x16a0, 0x16ea}, {0x16f1, 0x16f8}, {0x1700, 0x1711}, {0x171f, 0x1731}, {0x1740, 0x1751},
  {0x1760, 0x176c}, {0x176e, 0x1770}, {0x1780, 0x17b3}, {0x17d7, 0x17d7}, {0x17dc, 0x17dc}, {0x1820, 0x1878}, {0x1880, 0x1884}, {0x1887, 0x18a8},
  {0x18aa, 0x18aa}, {0x18b0, 0x18f5}, {0x1900, 0x191e}, {0x1950, 0x196d}, {0x1970, 0x1974}, {0x1980, 0x19ab}, {0x19b0, 0x19c9}, {0x1a00, 0x1a16},
  {0x1a20, 0x1a54}, {0x1aa7, 0x1aa7}, {0x1b05, 0x1b33}, {0x1b45, 0x1b4c}, {0x1b83, 0x1ba0}, {0x1bae, 0x1baf}, {0x1bba, 0x1be5}, {0x1c00, 0x1c23},
  {0x1c4d, 0x1c4f}, {0x1c5a, 0x1c7d}, {0x1c80, 0x1c8a}, {0x1c90, 0x1cba}, {0x1cbd, 0x1cbf}, {0x1ce9, 0x1cec}, {0x1cee, 0x1cf3}, {0x1cf5, 0x1cf6},
  {0x1cfa, 0x1cfa}, {0x1d00, 0x1dbf}, {0x1e00, 0x1f15}, {0x1f18, 0x1f1d}, {0x1f20, 0x1f45}, {0x1f48, 0x1f4d}, {0x1f50, 0x1f57}, {0x1f59, 0x1f59},
  {0x1f5b, 0x1f5b}, {0x1f5d, 0x1f5d}, {0x1f5f, 0x1f7d}, {0x1f80, 0x1fb4}, {0x1fb6, 0x1fbc}, {0x1fbe, 0x1fbe}, {0x1fc2, 0x1fc4}, {0x1fc6, 0x1fcc},
  {0x1fd0, 0x1fd3}, {0x1fd6, 0x1fdb}, {0x1fe0, 0x1fec}, {0x1ff2, 0x1ff4}, {0x1ff6, 0x1ffc}, {0x2071, 0x2071}, {0x207f, 0x207f}, {0x2090, 0x209c},
  {0x2102, 0x2102}, {0x2107, 0x2107}, {0x210a, 0x2113}, {0x2115, 0x2115}, {0x2119, 0x211d}, {0x2124, 0x2124}, {0x2126, 0x2126}, {0x2128, 0x2128},
  {0x212a, 0x212d}, {0x212f, 0x2139}, {0x213c, 0x213f}, {0x2145, 0x2149}, {0x214e, 0x214e}, {0x2183, 0x2184}, {0x2c00, 0x2ce4}, {0x2ceb, 0x2cee},
  {0x2cf2, 0x2cf3}, {0x2d00, 0x2d25}, {0x2d27, 0x2d27}, {0x2d2d, 0x2d2d}, {0x2d30, 0x2d67}, {0x2d6f, 0x2d6f}, {0x2d80, 0x2d96}, {0x2da0, 0x2da6},
  {0x2da8, 0x2dae}, {0x2db0, 0x2db6}, {0x2db8, 0x2dbe}, {0x2dc0, 0x2dc6}, {0x2dc8, 0x2dce}, {0x2dd0, 0x2dd6}, {0x2dd8, 0x2dde}, {0x2e2f, 0x2e2f},
  {0x3005, 0x3006}, {0x3031, 0x3035}, {0x303b, 0x303c}, {0x3041, 0x3096}, {0x309d, 0x309f}, {0x30a1, 0x30fa}, {0x30fc, 0x30ff}, {0x3105, 0x312f},
  {0x3131, 0x318e}, {0x31a0, 0x31bf}, {0x31f0, 0x31ff}, {0x3400, 0x4dbf}, {0x4e00, 0xa48c}, {0xa4d0, 0xa4fd}, {0xa500, 0xa60c}, {0xa610, 0xa61f},
  {0xa62a, 0xa62b}, {0xa640, 0xa66e}, {0xa67f, 0xa69d}, {0xa6a0, 0xa6e5}, {0xa717, 0xa71f}, {0xa722, 0xa788}, {0xa78b, 0xa7cd}, {0xa7d0, 0xa7d1},
  {0xa7d3, 0xa7d3}, {0xa7d5, 0xa7dc}, {0xa7f2, 0xa801}, {0xa803, 0xa805}, {0xa807, 0xa80a}, {0xa80c, 0xa822}, {0xa840, 0xa873}, {0xa882, 0xa8b3},
  {0xa8f2, 0xa8f7}, {0xa8fb, 0xa8fb}, {0xa8fd, 0xa8fe}, {0xa90a, 0xa925}, {0xa930, 0xa946}, {0xa960, 0xa97c}, {0xa984, 0xa9b2}, {0xa9cf, 0xa9cf},
  {0xa9e0, 0xa9e4}, {0xa9e6, 0xa9ef}, {0xa9fa, 0xa9fe}, {0xaa00, 0xaa28}, {0xaa40, 0xaa42}, {0xaa44, 0xaa4b}, {0xaa60, 0xaa76}, {0xaa7a, 0xaa7a},
  {0xaa7e, 0xaaaf}, {0xaab1, 0xaab1}, {0xaab5, 0xaab6}, {0xaab9, 0xaabd}, {0xaac0, 0xaac0}, {0xaac2, 0xaac2}, {0xaadb, 0xaadd}, {0xaae0, 0xaaea},
  {0xaaf2, 0xaaf4}, {0xab01, 0xab06}, {0xab09, 0xab0e}, {0xab11, 0xab16}, {0xab20, 0xab26}, {0xab28, 0xab2e}, {0xab30, 0xab5a}, {0xab5c, 0xab69},
  {0xab70, 0xabe2}, {0xac00, 0xd7a3}, {0xd7b0, 0xd7c6}, {0xd7cb, 0xd7fb}, {0xf900, 0xfa6d}, {0xfa70, 0xfad9}, {0xfb00, 0xfb06}, {0xfb13, 0xfb17},
  {0xfb1d, 0xfb1d}, {0xfb1f, 0xfb28}, {0xfb2a, 0xfb36}, {0xfb38, 0xfb3c}, {0xfb3e, 0xfb3e}, {0xfb40, 0xfb41}, {0xfb43, 0xfb44}, {0xfb46, 0xfbb1},
  {0xfbd3, 0xfd3d}, {0xfd50, 0xfd8f}, {0xfd92, 0xfdc7}, {0xfdf0, 0xfdfb}, {0xfe70, 0xfe74}, {0xfe76, 0xfefc}, {0xff21, 0xff3a}, {0xff41, 0xff5a},
  {0xff66, 0xffbe}, {0xffc2, 0xffc7}, {0xffca, 0xffcf}, {0xffd2, 0xffd7}, {0xffda, 0xffdc},
};

static const TSCharacterRange powershell_utf16_digit_ranges[] = {
  {'0', '9'}, {0x660, 0x669}, {0x6f0, 0x6f9}, {0x7c0, 0x7c9}, {0x966, 0x96f}, {0x9e6, 0x9ef}, {0xa66, 0xa6f}, {0xae6, 0xaef},
  {0xb66, 0xb6f}, {0xbe6, 0xbef}, {0xc66, 0xc6f}, {0xce6, 0xcef}, {0xd66, 0xd6f}, {0xde6, 0xdef}, {0xe50, 0xe59}, {0xed0, 0xed9},
  {0xf20, 0xf29}, {0x1040, 0x1049}, {0x1090, 0x1099}, {0x17e0, 0x17e9}, {0x1810, 0x1819}, {0x1946, 0x194f}, {0x19d0, 0x19d9}, {0x1a80, 0x1a89},
  {0x1a90, 0x1a99}, {0x1b50, 0x1b59}, {0x1bb0, 0x1bb9}, {0x1c40, 0x1c49}, {0x1c50, 0x1c59}, {0xa620, 0xa629}, {0xa8d0, 0xa8d9}, {0xa900, 0xa909},
  {0xa9d0, 0xa9d9}, {0xa9f0, 0xa9f9}, {0xaa50, 0xaa59}, {0xabf0, 0xabf9}, {0xff10, 0xff19},
};

static bool range_contains(const TSCharacterRange *ranges, size_t len, int32_t c)
{
    if (c < 0 || c > 0xFFFF) return false;
    return set_contains(ranges, (uint32_t)len, c);
}

static bool is_powershell_utf16_alpha(int32_t c)
{
    return range_contains(powershell_utf16_letter_ranges,
        sizeof(powershell_utf16_letter_ranges) / sizeof(powershell_utf16_letter_ranges[0]), c);
}

static bool is_powershell_utf16_alnum(int32_t c)
{
    return is_powershell_utf16_alpha(c) ||
        range_contains(powershell_utf16_digit_ranges,
            sizeof(powershell_utf16_digit_ranges) / sizeof(powershell_utf16_digit_ranges[0]), c);
}

// Parameter-shaped words and unbraced variable tokens in the generated
// grammar are ASCII. Keep those probes ASCII-only as well: Unicode variable
// shapes are owned by the adapter, while libc classification differs by host.
static bool is_powershell_ascii_alpha(int32_t c)
{
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
}

static bool is_powershell_ascii_alnum(int32_t c)
{
    return is_powershell_ascii_alpha(c) || (c >= '0' && c <= '9');
}

static bool is_powershell_hex_digit(int32_t c)
{
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') ||
        (c >= 'A' && c <= 'F');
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
        if (valid_symbols[OPTION_HEAD] && is_powershell_ascii_alpha(lexer->lookahead)) {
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
    if (!(is_powershell_utf16_alpha(lexer->lookahead) || lexer->lookahead == '_')) return false;
    while (is_powershell_utf16_alnum(lexer->lookahead) || lexer->lookahead == '_') {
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
    if (is_powershell_ascii_alnum(next) || next == '_') return false;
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
    while (base == 16 ? is_powershell_hex_digit(lexer->lookahead) : lexer->lookahead == '0' || lexer->lookahead == '1') {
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
