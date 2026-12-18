#include "tree_sitter/parser.h"

#include <wctype.h>

enum TokenType {
    AUTOMATIC_SEMICOLON,
    TEMPLATE_CHARS,
    TERNARY_QMARK,
    HTML_COMMENT,
    LOGICAL_OR,
    ESCAPE_SEQUENCE,
    REGEX_PATTERN,
    JSX_TEXT,
    JSX_DOUBLE_STRING_FRAGMENT,
    JSX_SINGLE_STRING_FRAGMENT,
    MODULE_AUTOMATIC_SEMICOLON,
    FROM,
    WITH,
    FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON,
    TYPE_MEMBER_AUTOMATIC_SEMICOLON,
    ERROR_RECOVERY,
};

static void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

static bool scan_template_chars(TSLexer *lexer) {
    lexer->result_symbol = TEMPLATE_CHARS;
    for (bool has_content = false;; has_content = true) {
        lexer->mark_end(lexer);
        switch (lexer->lookahead) {
            case '`':
                return has_content;
            case '\0':
                return false;
            case '$':
                advance(lexer);
                if (lexer->lookahead == '{') {
                    return has_content;
                }
                break;
            case '\\':
                return has_content;
            default:
                advance(lexer);
        }
    }
}

static bool is_line_terminator(int32_t ch) {
    return ch == '\n' || ch == '\r' || ch == 0x2028 || ch == 0x2029;
}

static bool is_space(int32_t ch) {
    return iswspace(ch) || ch == 0xa0 || ch == 0x1680 || (ch >= 0x2000 && ch <= 0x200a) || ch == 0x2028 ||
           ch == 0x2029 || ch == 0x202f || ch == 0x205f || ch == 0x3000 || ch == 0xfeff;
}

static bool scan_whitespace_and_comments(TSLexer *lexer, bool *scanned_comment, bool *line_break) {
    for (;;) {
        while (is_space(lexer->lookahead)) {
            *line_break |= is_line_terminator(lexer->lookahead);
            skip(lexer);
        }

        if (lexer->lookahead == '/') {
            skip(lexer);

            if (lexer->lookahead == '/') {
                skip(lexer);
                while (lexer->lookahead != 0 && !is_line_terminator(lexer->lookahead)) {
                    skip(lexer);
                }
                *scanned_comment = true;
            } else if (lexer->lookahead == '*') {
                skip(lexer);
                while (lexer->lookahead != 0) {
                    *line_break |= is_line_terminator(lexer->lookahead);
                    if (lexer->lookahead == '*') {
                        skip(lexer);
                        if (lexer->lookahead == '/') {
                            skip(lexer);
                            break;
                        }
                    } else {
                        skip(lexer);
                    }
                }
            } else {
                return false;
            }
        } else {
            return true;
        }
    }
}

static bool scan_module_continuation(TSLexer *lexer, const bool *valid_symbols) {
    const char *word;
    if (valid_symbols[FROM] && lexer->lookahead == 'f') {
        word = "from";
    } else if (valid_symbols[WITH] && lexer->lookahead == 'w') {
        word = "with";
    } else {
        return false;
    }
    while (*word) {
        if (lexer->lookahead != *word++) {
            return false;
        }
        skip(lexer);
    }
    int32_t ch = lexer->lookahead;
    return is_space(ch) || (ch < 0x80 && !iswalnum(ch) && ch != '_' && ch != '$' && ch != '\\');
}

static bool scan_automatic_semicolon(TSLexer *lexer, const bool *valid_symbols, bool *scanned_comment) {
    bool module = valid_symbols[MODULE_AUTOMATIC_SEMICOLON];
    lexer->result_symbol = module ? MODULE_AUTOMATIC_SEMICOLON : AUTOMATIC_SEMICOLON;
    lexer->mark_end(lexer);

    for (;;) {
        if (lexer->lookahead == 0) {
            return true;
        }
        if (lexer->lookahead == '}') {
            // Automatic semicolon insertion breaks detection of object patterns
            // in a typed context:
            //   type F = ({a}: {a: number}) => number;
            // Therefore, disable automatic semicolons when followed by typing
            do {
                skip(lexer);
            } while (iswspace(lexer->lookahead));
            if (lexer->lookahead == ':') {
                return valid_symbols[LOGICAL_OR]; // Don't return false if we're in a ternary by checking if || is valid
            }
            return true;
        }
        if (lexer->lookahead == '\n' ||
            ((module || valid_symbols[TYPE_MEMBER_AUTOMATIC_SEMICOLON]) &&
             (lexer->lookahead == '/' || is_line_terminator(lexer->lookahead)))) {
            break;
        }
        if (!is_space(lexer->lookahead)) {
            return false;
        }
        skip(lexer);
    }

    bool starts_with_comment = lexer->lookahead == '/';
    bool line_break = false;
    if (!scan_whitespace_and_comments(lexer, scanned_comment, &line_break)) {
        return module && line_break;
    }
    if (module) {
        return line_break && lexer->lookahead != ';' && !scan_module_continuation(lexer, valid_symbols);
    }
    if (lexer->lookahead == '<') {
        lexer->result_symbol = TYPE_MEMBER_AUTOMATIC_SEMICOLON;
        return valid_symbols[TYPE_MEMBER_AUTOMATIC_SEMICOLON] && line_break;
    }
    if (starts_with_comment) {
        return false;
    }

    switch (lexer->lookahead) {
        case '`':
        case ',':
        case '.':
        case ';':
        case '*':
        case '%':
        case '>':
        case '=':
        case '?':
        case '^':
        case '|':
        case '&':
        case '/':
        case ':':
            return false;

        case '{':
            if (valid_symbols[FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON]) {
                return false;
            }
            break;

            // Don't insert a semicolon before a '[' or '(', unless we're parsing
            // a type. Detect whether we're parsing a type or an expression using
            // the validity of a binary operator token.
        case '(':
        case '[':
            if (valid_symbols[LOGICAL_OR]) {
                return false;
            }
            break;

            // Insert a semicolon before `--` and `++`, but not before binary `+` or `-`.
        case '+':
            skip(lexer);
            return lexer->lookahead == '+';
        case '-':
            skip(lexer);
            return lexer->lookahead == '-';

            // Don't insert a semicolon before `!=`, but do insert one before a unary `!`.
        case '!':
            skip(lexer);
            return lexer->lookahead != '=';

            // Don't insert a semicolon before `in` or `instanceof`, but do insert one
            // before an identifier.
        case 'i':
            skip(lexer);

            if (lexer->lookahead != 'n') {
                return true;
            }
            skip(lexer);

            if (!iswalpha(lexer->lookahead)) {
                return false;
            }

            for (unsigned i = 0; i < 8; i++) {
                if (lexer->lookahead != "stanceof"[i]) {
                    return true;
                }
                skip(lexer);
            }

            if (!iswalpha(lexer->lookahead)) {
                return false;
            }
            break;
    }

    return true;
}

static bool scan_ternary_qmark(TSLexer *lexer) {
    for (;;) {
        if (!iswspace(lexer->lookahead)) {
            break;
        }
        skip(lexer);
    }

    if (lexer->lookahead == '?') {
        advance(lexer);

        /* Optional chaining. */
        if (lexer->lookahead == '?' || lexer->lookahead == '.') {
            return false;
        }

        lexer->mark_end(lexer);
        lexer->result_symbol = TERNARY_QMARK;

        /* TypeScript optional arguments contain the ?: sequence, possibly
           with whitespace. */
        for (;;) {
            if (!iswspace(lexer->lookahead)) {
                break;
            }
            advance(lexer);
        }

        if (lexer->lookahead == ':' || lexer->lookahead == ')' || lexer->lookahead == ',') {
            return false;
        }

        if (lexer->lookahead == '.') {
            advance(lexer);
            if (iswdigit(lexer->lookahead)) {
                return true;
            }
            return false;
        }
        return true;
    }
    return false;
}

static bool scan_closing_comment(TSLexer *lexer) {
    while (iswspace(lexer->lookahead) || lexer->lookahead == 0x2028 || lexer->lookahead == 0x2029) {
        skip(lexer);
    }

    const char *comment_start = "<!--";
    const char *comment_end = "-->";

    if (lexer->lookahead == '<') {
        for (unsigned i = 0; i < 4; i++) {
            if (lexer->lookahead != comment_start[i]) {
                return false;
            }
            advance(lexer);
        }
    } else if (lexer->lookahead == '-') {
        for (unsigned i = 0; i < 3; i++) {
            if (lexer->lookahead != comment_end[i]) {
                return false;
            }
            advance(lexer);
        }
    } else {
        return false;
    }

    while (lexer->lookahead != 0 && lexer->lookahead != '\n' && lexer->lookahead != 0x2028 &&
           lexer->lookahead != 0x2029) {
        advance(lexer);
    }

    lexer->result_symbol = HTML_COMMENT;
    lexer->mark_end(lexer);

    return true;
}

static inline bool is_ascii_alpha(int32_t c) {
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
}

static inline bool is_ascii_digit(int32_t c) {
    return c >= '0' && c <= '9';
}

static inline bool is_ascii_alnum(int32_t c) {
    return is_ascii_alpha(c) || is_ascii_digit(c);
}

static inline bool is_ascii_xdigit(int32_t c) {
    return is_ascii_digit(c) || (c >= 'A' && c <= 'F') || (c >= 'a' && c <= 'f');
}

static bool starts_html_character_reference(TSLexer *lexer) {
    advance(lexer);
    if (lexer->lookahead == '#') {
        advance(lexer);
        bool has_digits = false;
        if (lexer->lookahead == 'x' || lexer->lookahead == 'X') {
            advance(lexer);
            while (is_ascii_xdigit(lexer->lookahead)) {
                has_digits = true;
                advance(lexer);
            }
        } else {
            while (is_ascii_digit(lexer->lookahead)) {
                has_digits = true;
                advance(lexer);
            }
        }
        return has_digits && lexer->lookahead == ';';
    }
    if (is_ascii_alpha(lexer->lookahead)) {
        advance(lexer);
        while (is_ascii_alnum(lexer->lookahead)) {
            advance(lexer);
        }
        return lexer->lookahead == ';';
    }
    return false;
}

static bool scan_jsx_string_fragment(TSLexer *lexer, int32_t quote, enum TokenType symbol) {
    bool has_content = false;

    while (lexer->lookahead != 0 && lexer->lookahead != quote) {
        if (lexer->lookahead == '&') {
            lexer->mark_end(lexer);
            if (starts_html_character_reference(lexer)) {
                lexer->result_symbol = symbol;
                return has_content;
            }
            has_content = true;
            continue;
        }
        has_content = true;
        advance(lexer);
    }

    if (lexer->lookahead == 0) {
        return false;
    }

    lexer->mark_end(lexer);
    lexer->result_symbol = symbol;
    return has_content;
}

static bool scan_jsx_text(TSLexer *lexer) {
    // saw_text will be true if we see any non-whitespace content, or any whitespace content that is not a newline and
    // does not immediately follow a newline.
    bool saw_text = false;
    // at_newline will be true if we are currently at a newline, or if we are at whitespace that is not a newline but
    // immediately follows a newline.
    bool at_newline = false;

    while (lexer->lookahead != 0 && lexer->lookahead != '<' && lexer->lookahead != '>' && lexer->lookahead != '{' &&
           lexer->lookahead != '}') {
        if (lexer->lookahead == '&') {
            lexer->mark_end(lexer);
            if (starts_html_character_reference(lexer)) {
                lexer->result_symbol = JSX_TEXT;
                return saw_text;
            }
            at_newline = false;
            saw_text = true;
            continue;
        }
        bool is_wspace = iswspace(lexer->lookahead);
        if (lexer->lookahead == '\n') {
            at_newline = true;
        } else {
            // If at_newline is already true, and we see some whitespace, then it must stay true.
            // Otherwise, it should be false.
            //
            // See the table below to determine the logic for computing `saw_text`.
            //
            // |------------------------------------|
            // | at_newline | is_wspace | saw_text  |
            // |------------|-----------|-----------|
            // | false (0)  | false (0) | true  (1) |
            // | false (0)  | true  (1) | true  (1) |
            // | true  (1)  | false (0) | true  (1) |
            // | true  (1)  | true  (1) | false (0) |
            // |------------------------------------|

            at_newline &= is_wspace;
            if (!at_newline) {
                saw_text = true;
            }
        }

        advance(lexer);
    }

    lexer->mark_end(lexer);
    lexer->result_symbol = JSX_TEXT;
    return saw_text;
}

static inline bool external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    if (valid_symbols[TEMPLATE_CHARS]) {
        if (valid_symbols[AUTOMATIC_SEMICOLON]) {
            return false;
        }
        return scan_template_chars(lexer);
    }

    if (valid_symbols[JSX_DOUBLE_STRING_FRAGMENT] && !valid_symbols[AUTOMATIC_SEMICOLON]) {
        return scan_jsx_string_fragment(lexer, '"', JSX_DOUBLE_STRING_FRAGMENT);
    }

    if (valid_symbols[JSX_SINGLE_STRING_FRAGMENT] && !valid_symbols[AUTOMATIC_SEMICOLON]) {
        return scan_jsx_string_fragment(lexer, '\'', JSX_SINGLE_STRING_FRAGMENT);
    }

    if (valid_symbols[JSX_TEXT] && scan_jsx_text(lexer)) {
        return true;
    }

    if (valid_symbols[AUTOMATIC_SEMICOLON] || valid_symbols[FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON] ||
        valid_symbols[MODULE_AUTOMATIC_SEMICOLON]) {
        bool scanned_comment = false;
        bool ret = scan_automatic_semicolon(lexer, valid_symbols, &scanned_comment);
        if (!ret && !scanned_comment && valid_symbols[TERNARY_QMARK] && lexer->lookahead == '?') {
            return scan_ternary_qmark(lexer);
        }
        return ret;
    }
    if (valid_symbols[TERNARY_QMARK]) {
        return scan_ternary_qmark(lexer);
    }

    if (valid_symbols[HTML_COMMENT] && !valid_symbols[LOGICAL_OR] && !valid_symbols[ESCAPE_SEQUENCE] &&
        !valid_symbols[REGEX_PATTERN]) {
        return scan_closing_comment(lexer);
    }

    return false;
}
