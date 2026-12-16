#include "tree_sitter/array.h"
#include "tree_sitter/parser.h"

#include <assert.h>
#include <ctype.h>
#include <string.h>
#include <wctype.h>

enum TokenType {
    HEREDOC_START,
    SIMPLE_HEREDOC_BODY,
    HEREDOC_BODY_BEGINNING,
    HEREDOC_CONTENT,
    HEREDOC_END,
    FILE_DESCRIPTOR,
    EMPTY_VALUE,
    CONCAT,
    VARIABLE_NAME,
    TEST_UNARY_OPERATOR,
    TEST_BINARY_OPERATOR,
    REGEX,
    REGEX_NO_SLASH,
    REGEX_NO_SPACE,
    EXPANSION_WORD,
    EXTGLOB_PATTERN,
    BARE_DOLLAR,
    BRACE_START,
    IMMEDIATE_DOUBLE_HASH,
    EXTERNAL_EXPANSION_SYM_HASH,
    EXTERNAL_EXPANSION_SYM_BANG,
    EXTERNAL_EXPANSION_SYM_EQUAL,
    CLOSING_BRACE,
    CLOSING_BRACKET,
    DOUBLE_CLOSING_BRACKET,
    HEREDOC_ARROW,
    HEREDOC_ARROW_DASH,
    HERESTRING_ARROW,
    NEWLINE,
    OPENING_PAREN,
    ARITHMETIC_OPEN,
    EXPANSION_OPEN,
    ESAC,
    FILE_DESTINATION,
    ENTER_BACKTICKS,
    LEAVE_BACKTICKS,
    ERROR_RECOVERY,
};

typedef Array(uint8_t) Delimiter;

enum HeredocPhase { HEREDOC_OPENING, HEREDOC_PENDING, HEREDOC_EXPANDING, HEREDOC_AT_END, HEREDOC_REPLAY_LINE };

typedef struct {
    bool is_raw;
    enum HeredocPhase phase;
    bool allows_indent;
    Delimiter delimiter;
} Heredoc;

#define heredoc_new() { .phase = HEREDOC_OPENING, .delimiter = array_new() }

typedef struct {
    uint8_t last_glob_paren_depth;
    bool ext_was_in_double_quote;
    bool ext_saw_outside_quote;
    uint8_t backtick_depth;
    Array(Heredoc) heredocs;
} Scanner;

static inline void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static inline void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

static inline bool in_error_recovery(const bool *valid_symbols) { return valid_symbols[ERROR_RECOVERY]; }

static void trim_heredocs(Scanner *scanner, uint32_t count) {
    while (scanner->heredocs.size > count) {
        Heredoc heredoc = array_pop(&scanner->heredocs);
        array_delete(&heredoc.delimiter);
    }
}

static void reset(Scanner *scanner) {
    trim_heredocs(scanner, 0);
    scanner->last_glob_paren_depth = 0;
    scanner->ext_was_in_double_quote = false;
    scanner->ext_saw_outside_quote = false;
    scanner->backtick_depth = 0;
}

static unsigned serialize(Scanner *scanner, char *buffer) {
    uint32_t size = 0;

    buffer[size++] = (char)scanner->last_glob_paren_depth;
    buffer[size++] = (char)(scanner->ext_was_in_double_quote | (scanner->ext_saw_outside_quote << 1));
    buffer[size++] = (char)scanner->backtick_depth;
    buffer[size++] = (char)scanner->heredocs.size;

    for (uint32_t i = 0; i < scanner->heredocs.size; i++) {
        Heredoc *heredoc = array_get(&scanner->heredocs, i);
        if (size + 3 + sizeof(uint32_t) + heredoc->delimiter.size >= TREE_SITTER_SERIALIZATION_BUFFER_SIZE) {
            return 0;
        }

        buffer[size++] = (char)heredoc->is_raw;
        buffer[size++] = (char)heredoc->phase;
        buffer[size++] = (char)heredoc->allows_indent;

        memcpy(&buffer[size], &heredoc->delimiter.size, sizeof(uint32_t));
        size += sizeof(uint32_t);
        if (heredoc->delimiter.size > 0) {
            memcpy(&buffer[size], heredoc->delimiter.contents, heredoc->delimiter.size);
            size += heredoc->delimiter.size;
        }
    }
    return size;
}

static void deserialize(Scanner *scanner, const char *buffer, unsigned length) {
    if (length == 0) {
        reset(scanner);
    } else {
        uint32_t size = 0;
        if (length < 4) {
            reset(scanner);
            return;
        }
        uint8_t last_glob_paren_depth = buffer[size++];
        const uint8_t quotes = (uint8_t)buffer[size++];
        uint8_t backtick_depth = (uint8_t)buffer[size++];
        uint32_t heredoc_count = (unsigned char)buffer[size++];
        for (uint32_t i = 0; i < heredoc_count; i++) {
            Heredoc *heredoc = NULL;
            if (i < scanner->heredocs.size) {
                heredoc = array_get(&scanner->heredocs, i);
            } else {
                Heredoc new_heredoc = heredoc_new();
                array_push(&scanner->heredocs, new_heredoc);
                heredoc = array_back(&scanner->heredocs);
            }

            if (length - size < 3) {
                reset(scanner);
                return;
            }
            heredoc->is_raw = buffer[size++];
            heredoc->phase = (enum HeredocPhase)buffer[size++];
            heredoc->allows_indent = buffer[size++];

            if (length - size < sizeof(uint32_t)) {
                reset(scanner);
                return;
            }
            uint32_t delimiter_size;
            memcpy(&delimiter_size, &buffer[size], sizeof(uint32_t));
            if (delimiter_size > length - size - sizeof(uint32_t)) {
                reset(scanner);
                return;
            }
            size += sizeof(uint32_t);
            heredoc->delimiter.size = delimiter_size;
            array_reserve(&heredoc->delimiter, heredoc->delimiter.size);

            if (heredoc->delimiter.size > 0) {
                memcpy(heredoc->delimiter.contents, &buffer[size], heredoc->delimiter.size);
                size += heredoc->delimiter.size;
            }
        }
        if (size != length) {
            reset(scanner);
            return;
        }
        trim_heredocs(scanner, heredoc_count);
        scanner->last_glob_paren_depth = last_glob_paren_depth;
        scanner->ext_was_in_double_quote = quotes & 1;
        scanner->ext_saw_outside_quote = quotes & 2;
        scanner->backtick_depth = backtick_depth;
    }
}

static inline uint8_t next_uleb128_byte(uint32_t *codepoint) {
    const uint8_t byte = (uint8_t)(*codepoint & 0x7f);
    *codepoint >>= 7;
    return *codepoint ? (uint8_t)(byte | 0x80) : byte;
}

static bool append_delimiter_char(Delimiter *delimiter, int32_t c) {
    uint32_t codepoint = (uint32_t)c;
    do {
        if (delimiter->size >= TREE_SITTER_SERIALIZATION_BUFFER_SIZE) {
            return false;
        }
        array_push(delimiter, next_uleb128_byte(&codepoint));
    } while (codepoint);
    return true;
}

static bool scan_delimiter_escape(TSLexer *lexer, Heredoc *heredoc, int32_t quote) {
    advance(lexer);
    const int32_t escaped = lexer->lookahead;
    if (!escaped) {
        return false;
    }
    advance(lexer);
    if (escaped == '\r' && lexer->lookahead == '\n') {
        advance(lexer);
        return true;
    }
    if (escaped == '\n') {
        return true;
    }
    heredoc->is_raw = true;
    if (quote == '"' && escaped != '"' && escaped != '\\' && escaped != '$' && escaped != '`') {
        if (!append_delimiter_char(&heredoc->delimiter, '\\')) {
            return false;
        }
    }
    return append_delimiter_char(&heredoc->delimiter, escaped);
}

static bool heredoc_word_boundary(int32_t c) { return iswspace(c) || (c > 0 && c < 128 && strchr("><)(;&|", c)); }

static bool scan_heredoc_word(TSLexer *lexer, Heredoc *heredoc) {
    int32_t quote = 0;
    while (lexer->lookahead) {
        const int32_t c = lexer->lookahead;
        if (!heredoc->is_raw && !heredoc->delimiter.size && (c == ' ' || c == '\t')) {
            skip(lexer);
            continue;
        }
        if (!quote && heredoc_word_boundary(c)) {
            break;
        }
        if (c == '\\' && quote != '\'') {
            if (!scan_delimiter_escape(lexer, heredoc, quote)) {
                return false;
            }
            continue;
        }
        if (c == quote || (!quote && (c == '\'' || c == '"'))) {
            quote = quote ? 0 : c;
            heredoc->is_raw = true;
        } else if (!append_delimiter_char(&heredoc->delimiter, c)) {
            return false;
        }
        advance(lexer);
    }
    return !quote && (heredoc->is_raw || heredoc->delimiter.size > 0);
}

static inline bool scan_bare_dollar(const Scanner *scanner, TSLexer *lexer) {
    advance(lexer);
    lexer->result_symbol = BARE_DOLLAR;
    lexer->mark_end(lexer);
    const int32_t c = lexer->lookahead;
    if (scanner->backtick_depth && c == '\\') {
        advance(lexer);
        return lexer->lookahead == '\x60';
    }
    return iswspace(c) || lexer->eof(lexer) || (scanner->backtick_depth && c == '`') ||
           (c > 0 && c < 128 && ispunct(c) && !strchr("{([*@?!#-$_'`\\", c));
}

static bool scan_heredoc_start(Scanner *scanner, TSLexer *lexer) {
    Heredoc *heredoc = array_back(&scanner->heredocs);
    if (!scan_heredoc_word(lexer, heredoc)) {
        array_clear(&heredoc->delimiter);
        heredoc->is_raw = false;
        return false;
    }

    heredoc->phase = HEREDOC_PENDING;
    uint32_t first_pending = scanner->heredocs.size - 1;
    while (first_pending > 0 && array_get(&scanner->heredocs, first_pending - 1)->phase == HEREDOC_PENDING) {
        first_pending--;
    }
    if (first_pending != scanner->heredocs.size - 1) {
        Heredoc pending = array_pop(&scanner->heredocs);
        array_insert(&scanner->heredocs, first_pending, pending);
    }
    lexer->result_symbol = HEREDOC_START;
    return true;
}

static bool heredoc_expansion_follows(int32_t c) {
    return iswalnum(c) || (c > 0 && c < 128 && strchr("{(*@?!#-$_", c));
}

enum HeredocMatch { HEREDOC_TEXT, HEREDOC_PREFIX_EXPANSION, HEREDOC_EXACT_END };

static enum HeredocMatch scan_heredoc_end_identifier(const Heredoc *heredoc, TSLexer *lexer, bool backtick_end) {
    const Delimiter *delimiter = &heredoc->delimiter;
    enum HeredocMatch mismatch = HEREDOC_TEXT;
    for (uint32_t i = 0; i < delimiter->size;) {
        uint32_t codepoint = (uint32_t)lexer->lookahead;
        do {
            if (i >= delimiter->size || *array_get(delimiter, i) != next_uleb128_byte(&codepoint)) {
                return mismatch;
            }
            i++;
        } while (codepoint);
        const bool dollar = lexer->lookahead == '$';
        advance(lexer);
        if (dollar && !heredoc->is_raw && heredoc_expansion_follows(lexer->lookahead)) {
            mismatch = HEREDOC_PREFIX_EXPANSION;
        }
    }
    if (lexer->lookahead == '\n' || lexer->lookahead == '\r' || (delimiter->size > 0 && lexer->eof(lexer)) ||
        (backtick_end && lexer->lookahead == '`')) {
        return HEREDOC_EXACT_END;
    }
    return mismatch;
}

static bool scan_heredoc_line_start(Heredoc *heredoc, TSLexer *lexer, bool *has_content, bool backtick_end) {
    if (heredoc->allows_indent) {
        while (lexer->lookahead == '\t') {
            lexer->advance(lexer, !*has_content);
        }
    }
    lexer->mark_end(lexer);
    const enum HeredocMatch match = scan_heredoc_end_identifier(heredoc, lexer, backtick_end);
    if (match != HEREDOC_TEXT) {
        heredoc->phase = match == HEREDOC_EXACT_END ? HEREDOC_AT_END : HEREDOC_REPLAY_LINE;
        return true;
    }
    *has_content = *has_content || lexer->get_column(lexer) != 0;
    return false;
}

static bool scan_heredoc_content(Heredoc *heredoc, TSLexer *lexer, bool backtick_end) {
    const bool expanding = heredoc->phase != HEREDOC_PENDING;
    bool has_content = false;
    bool line_start = heredoc->phase != HEREDOC_REPLAY_LINE && lexer->get_column(lexer) == 0;

    for (;;) {
        if (line_start && scan_heredoc_line_start(heredoc, lexer, &has_content, backtick_end)) {
            break;
        }
        if (!lexer->lookahead) {
            if (!lexer->eof(lexer) || !has_content) {
                return false;
            }
            lexer->mark_end(lexer);
            heredoc->phase = HEREDOC_AT_END;
            break;
        }

        line_start = lexer->lookahead == '\n';
        if (!heredoc->is_raw && lexer->lookahead == '$') {
            lexer->mark_end(lexer);
            advance(lexer);
            if (heredoc_expansion_follows(lexer->lookahead)) {
                if (expanding && !has_content) {
                    return false;
                }
                heredoc->phase = HEREDOC_EXPANDING;
                break;
            }
        } else if (!heredoc->is_raw && lexer->lookahead == '\\') {
            advance(lexer);
            if (!lexer->eof(lexer)) {
                advance(lexer);
            }
        } else {
            lexer->advance(lexer, line_start && !has_content);
        }
        has_content = true;
    }
    if (expanding) {
        lexer->result_symbol = HEREDOC_CONTENT;
    } else {
        lexer->result_symbol = heredoc->phase == HEREDOC_AT_END ? SIMPLE_HEREDOC_BODY : HEREDOC_BODY_BEGINNING;
    }
    return true;
}

static bool redirect_word_follows(TSLexer *lexer) {
    lexer->mark_end(lexer);
    for (;;) {
        while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
            advance(lexer);
        }
        if (lexer->lookahead != '\\') {
            const int32_t c = lexer->lookahead;
            if (!c || c == '#' || c == '\n' || c == '\r') {
                return false;
            }
            return lexer->result_symbol == HERESTRING_ARROW || lexer->result_symbol == FILE_DESTINATION ||
                   !heredoc_word_boundary(c);
        }
        advance(lexer);
        if (lexer->lookahead == '\r') {
            advance(lexer);
        }
        if (lexer->lookahead != '\n') {
            return !lexer->eof(lexer);
        }
        advance(lexer);
    }
}

static bool scan_redirect_arrow(Scanner *scanner, TSLexer *lexer, const bool *valid_symbols) {
    advance(lexer);
    if (lexer->lookahead != '<') {
        return false;
    }
    advance(lexer);
    if (lexer->lookahead == '<') {
        advance(lexer);
        lexer->result_symbol = HERESTRING_ARROW;
        return valid_symbols[HERESTRING_ARROW] && redirect_word_follows(lexer);
    }
    if (!valid_symbols[HEREDOC_ARROW] || lexer->lookahead == '=') {
        return false;
    }
    Heredoc heredoc = heredoc_new();
    heredoc.allows_indent = lexer->lookahead == '-';
    if (heredoc.allows_indent) {
        advance(lexer);
    }
    lexer->result_symbol = heredoc.allows_indent ? HEREDOC_ARROW_DASH : HEREDOC_ARROW;
    if (!redirect_word_follows(lexer)) {
        return false;
    }
    array_push(&scanner->heredocs, heredoc);
    return true;
}

static bool scan_pattern_escape(TSLexer *lexer) {
    advance(lexer);
    if (lexer->eof(lexer)) {
        return false;
    }
    advance(lexer);
    return true;
}

typedef struct {
    uint32_t paren;
    uint32_t bracket;
    uint32_t brace;
} PatternDepth;

static bool pattern_continues(PatternDepth *depth, int32_t c) {
    uint32_t *closing;
    switch (c) {
        case '(':
            depth->paren++;
            return true;
        case '[':
            depth->bracket++;
            return true;
        case '{':
            depth->brace++;
            return true;
        case ')':
            closing = &depth->paren;
            break;
        case ']':
            closing = &depth->bracket;
            break;
        case '}':
            closing = &depth->brace;
            break;
        default:
            return true;
    }
    if (*closing == 0) {
        return false;
    }
    (*closing)--;
    return true;
}

static bool scan_regex_atom(TSLexer *lexer, enum TokenType kind) {
    const int32_t c = lexer->lookahead;
    if (c == '\\') {
        return scan_pattern_escape(lexer);
    }
    advance(lexer);
    if (c != '\'' && (c != '"' || kind == REGEX)) {
        return true;
    }
    while (lexer->lookahead != c) {
        if (c == '"' && lexer->lookahead == '\\') {
            advance(lexer);
        }
        if (lexer->eof(lexer)) {
            return false;
        }
        advance(lexer);
    }
    advance(lexer);
    return true;
}

static bool arithmetic_close(TSLexer *lexer) {
    advance(lexer);
    while (lexer->lookahead == '\\') {
        advance(lexer);
        if (lexer->lookahead == '\r') {
            advance(lexer);
        }
        if (lexer->lookahead != '\n') {
            return false;
        }
        advance(lexer);
    }
    return lexer->lookahead == ')';
}

static bool scan_shell_atom(TSLexer *lexer) {
    if (lexer->lookahead != '$') {
        return scan_regex_atom(lexer, REGEX_NO_SPACE);
    }
    advance(lexer);
    if (lexer->lookahead != '\'') {
        return true;
    }
    advance(lexer);
    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        advance(lexer);
        if (c == '\'') {
            return true;
        }
        if (c == '\\' && !lexer->eof(lexer)) {
            advance(lexer);
        }
    }
    return false;
}

static int case_word(TSLexer *lexer) {
    const char *word = lexer->lookahead == 'c' ? "case" : "esac";
    for (const char *p = word; *p; p++) {
        if (lexer->lookahead != *p) {
            return 0;
        }
        advance(lexer);
    }
    if (!heredoc_word_boundary(lexer->lookahead)) {
        return 0;
    }
    return *word == 'c' ? 1 : -1;
}

enum GroupPosition { COMMAND_START, WORD_START, IN_WORD, IN_COMMENT };

typedef struct {
    uint32_t cases;
    enum GroupPosition position;
} GroupContext;

static bool scan_group_word(GroupContext *group, TSLexer *lexer) {
    const int32_t c = lexer->lookahead;
    if (c == '\n') {
        group->position = COMMAND_START;
    } else if (group->position == IN_COMMENT) {
        return false;
    } else if (c == ';' || c == '&' || c == '|') {
        group->position = COMMAND_START;
    } else if (iswspace(c)) {
        if (group->position == IN_WORD) {
            group->position = WORD_START;
        }
    } else if (c == '#' && group->position != IN_WORD) {
        group->position = IN_COMMENT;
    } else {
        const enum GroupPosition position = group->position;
        group->position = IN_WORD;
        if (position == COMMAND_START && (c == 'c' || c == 'e')) {
            const int change = case_word(lexer);
            if (change > 0 || group->cases) {
                group->cases += change;
            }
            return true;
        }
    }
    return false;
}

static bool scan_arithmetic_open(TSLexer *lexer, enum TokenType kind) {
    advance(lexer);
    lexer->mark_end(lexer);
    lexer->result_symbol = kind;
    uint32_t depth = 1;
    GroupContext group = {.position = COMMAND_START};
    while (!lexer->eof(lexer)) {
        if (depth == 1 && kind == EXPANSION_OPEN && scan_group_word(&group, lexer)) {
            continue;
        }
        if (lexer->lookahead == '(') {
            depth++;
        } else if (lexer->lookahead == ')' && --depth == 0) {
            return group.position == IN_COMMENT || group.cases || arithmetic_close(lexer);
        }
        if (!scan_shell_atom(lexer)) {
            return false;
        }
    }
    return false;
}

static bool scan_regex(TSLexer *lexer, enum TokenType kind) {
    PatternDepth depth = {0};
    bool consumed = false;
    bool has_pattern = false;
    lexer->result_symbol = kind;
    lexer->mark_end(lexer);
    while (lexer->lookahead) {
        const int32_t c = lexer->lookahead;
        if (kind == REGEX_NO_SLASH && c == '/') {
            lexer->mark_end(lexer);
            return consumed;
        }
        if (kind == REGEX_NO_SPACE && !depth.paren && iswspace(c)) {
            lexer->mark_end(lexer);
            return has_pattern;
        }
        if (!pattern_continues(&depth, c)) {
            return consumed;
        }
        if (!scan_regex_atom(lexer, kind)) {
            return false;
        }
        if (c == '$' && lexer->lookahead == '(' && (kind == REGEX_NO_SPACE || (kind == REGEX_NO_SLASH && !consumed))) {
            return false;
        }
        if (kind == REGEX_NO_SPACE) {
            if (c == '$' && iswspace(lexer->lookahead)) {
                lexer->mark_end(lexer);
                return true;
            }
            has_pattern |= !iswalnum(c) && c != '$' && c != '-' && c != '_' && c != '\'';
        }
        consumed = true;
        if (!iswspace(c) || (kind == REGEX && depth.paren)) {
            lexer->mark_end(lexer);
        }
    }
    return false;
}

static bool scan_glob_tail(Scanner *scanner, TSLexer *lexer, bool has_glob) {
    PatternDepth depth = {.paren = scanner->last_glob_paren_depth};
    lexer->result_symbol = EXTGLOB_PATTERN;
    while (lexer->lookahead) {
        lexer->mark_end(lexer);
        const int32_t c = lexer->lookahead;
        if (iswspace(c) || !pattern_continues(&depth, c) ||
            (c == '|' && !depth.paren && !depth.bracket && !depth.brace)) {
            scanner->last_glob_paren_depth = 0;
            return has_glob;
        }
        if (c == '"' || c == '\'') {
            scanner->last_glob_paren_depth = depth.paren;
            return has_glob;
        }
        if (c == '\\') {
            if (!scan_pattern_escape(lexer)) {
                return false;
            }
        } else {
            advance(lexer);
        }
        has_glob |= !iswalpha(c) && c != '.';
        if (c == '$' && (lexer->lookahead == '(' || lexer->lookahead == '{' || lexer->lookahead == '\'')) {
            scanner->last_glob_paren_depth = depth.paren;
            return has_glob;
        }
    }
    return false;
}

static bool is_test_unary_operator_spelling(int32_t first, uint32_t count) {
    if (count == 1) {
        switch (first) {
            case 'a':
            case 'b':
            case 'c':
            case 'd':
            case 'e':
            case 'f':
            case 'g':
            case 'h':
            case 'k':
            case 'n':
            case 'o':
            case 'p':
            case 'r':
            case 's':
            case 't':
            case 'u':
            case 'v':
            case 'w':
            case 'x':
            case 'z':
            case 'G':
            case 'L':
            case 'N':
            case 'O':
            case 'R':
            case 'S':
                return true;
            default:
                return false;
        }
    }
    return false;
}

static bool is_test_binary_operator_spelling(int32_t first, int32_t second, uint32_t count) {
    if (count == 2) {
        return (first == 'e' && second == 'q') || (first == 'n' && second == 'e') ||
               (first == 'l' && second == 't') || (first == 'l' && second == 'e') ||
               (first == 'g' && second == 't') || (first == 'g' && second == 'e') ||
               (first == 'e' && second == 'f') || (first == 'n' && second == 't') ||
               (first == 'o' && second == 't');
    }
    return false;
}

static bool scan(Scanner *scanner, TSLexer *lexer, const bool *valid_symbols) {
    if (valid_symbols[FILE_DESTINATION] && !in_error_recovery(valid_symbols)) {
        lexer->result_symbol = FILE_DESTINATION;
        return redirect_word_follows(lexer);
    }
    if (valid_symbols[LEAVE_BACKTICKS] && scanner->backtick_depth && !in_error_recovery(valid_symbols)) {
        scanner->backtick_depth--;
        lexer->result_symbol = LEAVE_BACKTICKS;
        return true;
    }
    if (valid_symbols[ENTER_BACKTICKS] && scanner->backtick_depth < UINT8_MAX && !in_error_recovery(valid_symbols)) {
        scanner->backtick_depth++;
        lexer->result_symbol = ENTER_BACKTICKS;
        return true;
    }
    if (lexer->lookahead == '(' && !in_error_recovery(valid_symbols)) {
        if (valid_symbols[EXPANSION_OPEN]) {
            return scan_arithmetic_open(lexer, EXPANSION_OPEN);
        }
        if (valid_symbols[ARITHMETIC_OPEN]) {
            return scan_arithmetic_open(lexer, ARITHMETIC_OPEN);
        }
    }
    if (valid_symbols[CONCAT] && !in_error_recovery(valid_symbols)) {
        const bool expansion_tail = valid_symbols[CLOSING_BRACE] && !valid_symbols[EXPANSION_WORD];
        const bool word_tail = expansion_tail && !valid_symbols[EXTERNAL_EXPANSION_SYM_HASH];
        if ((expansion_tail && lexer->lookahead == ')') ||
            (word_tail && (lexer->lookahead == '<' || lexer->lookahead == '>' || lexer->lookahead == '\\' ||
                           lexer->lookahead == ';'))) {
            lexer->result_symbol = CONCAT;
            return true;
        }
        if (!(lexer->lookahead == 0 || iswspace(lexer->lookahead) || lexer->lookahead == '>' ||
              lexer->lookahead == '<' || lexer->lookahead == ')' || lexer->lookahead == '(' ||
              lexer->lookahead == ';' || lexer->lookahead == '&' || lexer->lookahead == '|' ||
              (lexer->lookahead == '}' && valid_symbols[CLOSING_BRACE]) ||
              (lexer->lookahead == ']' && valid_symbols[CLOSING_BRACKET]))) {
            lexer->result_symbol = CONCAT;
            if (lexer->lookahead == ']' && valid_symbols[DOUBLE_CLOSING_BRACKET] && lexer->get_column(lexer) == 0) {
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead != ']') {
                    return true;
                }
                advance(lexer);
                return !lexer->eof(lexer) && !heredoc_word_boundary(lexer->lookahead);
            }
            if (lexer->lookahead == '`') {
                return !scanner->backtick_depth;
            }
            // A final unpaired backslash is literal and stays in the current word.
            if (lexer->lookahead == '\\') {
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead == '"' || lexer->lookahead == '\'' || lexer->lookahead == '\\' ||
                    lexer->eof(lexer)) {
                    return true;
                }
            } else {
                return true;
            }
        }
        if (iswspace(lexer->lookahead) && expansion_tail) {
            lexer->result_symbol = CONCAT;
            return true;
        }
    }

    if (valid_symbols[IMMEDIATE_DOUBLE_HASH] && !in_error_recovery(valid_symbols)) {
        // advance two # and ensure not } after
        if (lexer->lookahead == '#') {
            lexer->mark_end(lexer);
            advance(lexer);
            if (lexer->lookahead == '#') {
                advance(lexer);
                if (lexer->lookahead != '}') {
                    lexer->result_symbol = IMMEDIATE_DOUBLE_HASH;
                    lexer->mark_end(lexer);
                    return true;
                }
            }
        }
    }

    if (valid_symbols[EXTERNAL_EXPANSION_SYM_HASH] && !in_error_recovery(valid_symbols)) {
        if (lexer->lookahead == '#' || lexer->lookahead == '=' || lexer->lookahead == '!') {
            lexer->result_symbol = lexer->lookahead == '#'   ? EXTERNAL_EXPANSION_SYM_HASH
                                   : lexer->lookahead == '!' ? EXTERNAL_EXPANSION_SYM_BANG
                                                             : EXTERNAL_EXPANSION_SYM_EQUAL;
            advance(lexer);
            lexer->mark_end(lexer);
            if (lexer->result_symbol != EXTERNAL_EXPANSION_SYM_EQUAL &&
                (lexer->lookahead == ':' || lexer->lookahead == '=' || lexer->lookahead == '-' ||
                 lexer->lookahead == '+' || lexer->lookahead == '?')) {
                return true;
            }
            while (lexer->lookahead == '#' || lexer->lookahead == '=' || lexer->lookahead == '!') {
                advance(lexer);
            }
            while (iswspace(lexer->lookahead)) {
                skip(lexer);
            }
            if (lexer->lookahead == '}') {
                return true;
            }
            return false;
        }
    }

    if (valid_symbols[EMPTY_VALUE]) {
        if (iswspace(lexer->lookahead) || lexer->eof(lexer) || lexer->lookahead == ';' || lexer->lookahead == '&') {
            lexer->result_symbol = EMPTY_VALUE;
            return true;
        }
    }

    if (scanner->heredocs.size > 0 && !in_error_recovery(valid_symbols)) {
        Heredoc *heredoc = array_back(&scanner->heredocs);
        const bool backtick_end = scanner->backtick_depth && (scanner->heredocs.size == 1 ||
            array_get(&scanner->heredocs, scanner->heredocs.size - 2)->phase != HEREDOC_PENDING);
        if (heredoc->phase == HEREDOC_OPENING && valid_symbols[HEREDOC_START]) {
            return scan_heredoc_start(scanner, lexer);
        }
        if ((heredoc->phase == HEREDOC_PENDING &&
             (valid_symbols[HEREDOC_BODY_BEGINNING] || valid_symbols[SIMPLE_HEREDOC_BODY])) ||
            ((heredoc->phase == HEREDOC_EXPANDING || heredoc->phase == HEREDOC_REPLAY_LINE) &&
             valid_symbols[HEREDOC_CONTENT])) {
            return scan_heredoc_content(heredoc, lexer, backtick_end);
        }
        if (heredoc->phase == HEREDOC_AT_END && valid_symbols[HEREDOC_END]) {
            if (scan_heredoc_end_identifier(heredoc, lexer, backtick_end) != HEREDOC_EXACT_END) {
                return false;
            }
            trim_heredocs(scanner, scanner->heredocs.size - 1);
            lexer->result_symbol = HEREDOC_END;
            return true;
        }
    }

    const bool glob_suffix =
        valid_symbols[EXTGLOB_PATTERN] && !valid_symbols[BRACE_START] && !iswspace(lexer->lookahead);
    if (valid_symbols[BARE_DOLLAR] && !valid_symbols[EXPANSION_WORD] && !in_error_recovery(valid_symbols) && lexer->lookahead == '$') {
        if (valid_symbols[REGEX_NO_SPACE]) {
            return scan_regex(lexer, REGEX_NO_SPACE);
        }
        return scan_bare_dollar(scanner, lexer);
    }
    if ((valid_symbols[TEST_UNARY_OPERATOR] || valid_symbols[TEST_BINARY_OPERATOR]) && !valid_symbols[EXPANSION_WORD]) {
        while (iswspace(lexer->lookahead) && lexer->lookahead != '\n') {
            skip(lexer);
        }

        if (lexer->lookahead == '\\') {
            if (valid_symbols[EXTGLOB_PATTERN]) {
                goto extglob_pattern;
            }
            if (valid_symbols[REGEX_NO_SPACE]) {
                goto regex;
            }
            skip(lexer);

            if (lexer->eof(lexer)) {
                return false;
            }

            if (lexer->lookahead == '\r') {
                skip(lexer);
                if (lexer->lookahead == '\n') {
                    skip(lexer);
                }
            } else if (lexer->lookahead == '\n') {
                skip(lexer);
            } else {
                return false;
            }

            while (iswspace(lexer->lookahead)) {
                skip(lexer);
            }
        }

        if (lexer->lookahead == '\n' && !valid_symbols[NEWLINE]) {
            skip(lexer);

            while (iswspace(lexer->lookahead)) {
                skip(lexer);
            }
        }

        if (valid_symbols[BARE_DOLLAR] && !in_error_recovery(valid_symbols) && lexer->lookahead == '$') {
            if (valid_symbols[REGEX_NO_SPACE]) {
                return scan_regex(lexer, REGEX_NO_SPACE);
            }
            return scan_bare_dollar(scanner, lexer);
        }
        if (lexer->lookahead == '-') {
            advance(lexer);

            uint32_t count = 0;
            int32_t first = 0;
            int32_t second = 0;
            while (iswalpha(lexer->lookahead)) {
                if (count == 0) {
                    first = lexer->lookahead;
                } else if (count == 1) {
                    second = lexer->lookahead;
                }
                count++;
                advance(lexer);
            }

            const bool unary_spelling = is_test_unary_operator_spelling(first, count);
            const bool binary_spelling = is_test_binary_operator_spelling(first, second, count);
            const bool operator_spelling = unary_spelling || binary_spelling;
            const enum TokenType operator_symbol =
                unary_spelling ? TEST_UNARY_OPERATOR : TEST_BINARY_OPERATOR;
            const bool operator_valid =
                unary_spelling ? valid_symbols[TEST_UNARY_OPERATOR] : valid_symbols[TEST_BINARY_OPERATOR];

            if (operator_spelling && iswspace(lexer->lookahead)) {
                if (!operator_valid) {
                    return false;
                }
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead == '}' && valid_symbols[CLOSING_BRACE]) {
                    if (valid_symbols[EXPANSION_WORD]) {
                        lexer->mark_end(lexer);
                        lexer->result_symbol = EXPANSION_WORD;
                        return true;
                    }
                    return false;
                }
                lexer->result_symbol = operator_symbol;
                return true;
            }
            if (operator_spelling &&
                (lexer->lookahead == ')' || lexer->lookahead == ']')) {
                if (!operator_valid) {
                    return false;
                }
                lexer->mark_end(lexer);
                lexer->result_symbol = operator_symbol;
                return true;
            }
            if (iswspace(lexer->lookahead) && valid_symbols[EXTGLOB_PATTERN] && count == 0) {
                lexer->result_symbol = EXTGLOB_PATTERN;
                return true;
            }
            if (iswspace(lexer->lookahead) && valid_symbols[TEST_UNARY_OPERATOR] &&
                valid_symbols[TEST_BINARY_OPERATOR]) {
                return false;
            }
        }
    }

    if ((valid_symbols[VARIABLE_NAME] || valid_symbols[FILE_DESCRIPTOR] || valid_symbols[HEREDOC_ARROW] ||
         valid_symbols[HERESTRING_ARROW]) &&
        !valid_symbols[REGEX_NO_SLASH] && !in_error_recovery(valid_symbols)) {
        for (;;) {
            if ((lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\r' ||
                 (lexer->lookahead == '\n' && !valid_symbols[NEWLINE])) &&
                !valid_symbols[EXPANSION_WORD]) {
                skip(lexer);
            } else if (lexer->lookahead == '\\') {
                if (valid_symbols[EXPANSION_WORD]) {
                    goto expansion_word;
                }
                skip(lexer);

                if (lexer->eof(lexer)) {
                    lexer->mark_end(lexer);
                    lexer->result_symbol = VARIABLE_NAME;
                    return true;
                }

                if (lexer->lookahead == '\r') {
                    skip(lexer);
                }
                if (lexer->lookahead == '\n') {
                    skip(lexer);
                } else {
                    return false;
                }
            } else {
                break;
            }
        }

        // no '*', '@', '?', '-', '$', '0', '_'
        if (!valid_symbols[EXPANSION_WORD] &&
            (lexer->lookahead == '*' || lexer->lookahead == '@' || lexer->lookahead == '?' || lexer->lookahead == '-' ||
             (lexer->lookahead == '0' && !valid_symbols[FILE_DESCRIPTOR]) || lexer->lookahead == '_')) {
            lexer->mark_end(lexer);
            advance(lexer);
            if (lexer->lookahead == '=' || lexer->lookahead == '[' || lexer->lookahead == ':' ||
                lexer->lookahead == '-' || lexer->lookahead == '%' || lexer->lookahead == '#' ||
                lexer->lookahead == '/') {
                return false;
            }
            if (valid_symbols[EXTGLOB_PATTERN] && iswspace(lexer->lookahead)) {
                lexer->mark_end(lexer);
                lexer->result_symbol = EXTGLOB_PATTERN;
                return true;
            }
        }

        if ((valid_symbols[HEREDOC_ARROW] || valid_symbols[HERESTRING_ARROW]) && lexer->lookahead == '<') {
            return scan_redirect_arrow(scanner, lexer, valid_symbols);
        }

        bool is_number = true;
        if (iswdigit(lexer->lookahead)) {
            advance(lexer);
        } else if (iswalpha(lexer->lookahead) || lexer->lookahead == '_') {
            is_number = false;
            advance(lexer);
        } else {
            if (lexer->lookahead == '{') {
                goto brace_start;
            }
            if (valid_symbols[EXPANSION_WORD]) {
                goto expansion_word;
            }
            if (valid_symbols[EXTGLOB_PATTERN]) {
                goto extglob_pattern;
            }
            return false;
        }

        for (;;) {
            if (iswdigit(lexer->lookahead)) {
                advance(lexer);
            } else if (iswalpha(lexer->lookahead) || lexer->lookahead == '_') {
                is_number = false;
                advance(lexer);
            } else {
                break;
            }
        }

        if (is_number && valid_symbols[FILE_DESCRIPTOR] && (lexer->lookahead == '>' || lexer->lookahead == '<')) {
            lexer->result_symbol = FILE_DESCRIPTOR;
            return true;
        }

        if (valid_symbols[VARIABLE_NAME]) {
            if (lexer->lookahead == '+') {
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead == '=' || lexer->lookahead == ':' || valid_symbols[CLOSING_BRACE]) {
                    lexer->result_symbol = VARIABLE_NAME;
                    return true;
                }
                return false;
            }
            if (lexer->lookahead == '/') {
                return false;
            }
            if (lexer->lookahead == '=' || lexer->lookahead == '[' ||
                (lexer->lookahead == ':' && !valid_symbols[CLOSING_BRACE] && !valid_symbols[OPENING_PAREN] &&
                 !(valid_symbols[TEST_UNARY_OPERATOR] || valid_symbols[TEST_BINARY_OPERATOR])) ||
                lexer->lookahead == '%' ||
                (lexer->lookahead == '#' && !is_number) || lexer->lookahead == '@' ||
                (lexer->lookahead == '-' && valid_symbols[CLOSING_BRACE])) {
                lexer->mark_end(lexer);
                lexer->result_symbol = VARIABLE_NAME;
                return true;
            }

            if (lexer->lookahead == '?') {
                lexer->mark_end(lexer);
                advance(lexer);
                lexer->result_symbol = VARIABLE_NAME;
                return iswalpha(lexer->lookahead);
            }
        }

        return false;
    }

regex:
    if ((valid_symbols[REGEX] || valid_symbols[REGEX_NO_SLASH] || valid_symbols[REGEX_NO_SPACE]) &&
        !in_error_recovery(valid_symbols)) {
        const enum TokenType kind = valid_symbols[REGEX_NO_SLASH]   ? REGEX_NO_SLASH
                                    : valid_symbols[REGEX_NO_SPACE] ? REGEX_NO_SPACE
                                                                    : REGEX;
        if (kind != REGEX_NO_SLASH) {
            while (iswspace(lexer->lookahead)) {
                skip(lexer);
            }
        }
        if (lexer->lookahead != '"' && (lexer->lookahead != '\'' || kind != REGEX) &&
            (lexer->lookahead != '`' || kind != REGEX_NO_SPACE)) {
            return scan_regex(lexer, kind);
        }
    }

extglob_pattern:
    if (valid_symbols[EXTGLOB_PATTERN] && (valid_symbols[BRACE_START] || glob_suffix) &&
        !in_error_recovery(valid_symbols)) {
        // first skip ws, then check for ? * + @ !
        while (iswspace(lexer->lookahead)) {
            skip(lexer);
        }

        if (lexer->lookahead == '?' || lexer->lookahead == '*' || lexer->lookahead == '+' || lexer->lookahead == '@' ||
            lexer->lookahead == '!' || lexer->lookahead == '-' || lexer->lookahead == ')' || lexer->lookahead == '\\' ||
            lexer->lookahead == '.' || lexer->lookahead == '[' || iswalpha(lexer->lookahead) ||
            (glob_suffix && (lexer->lookahead == ']' || lexer->lookahead == '_' || lexer->lookahead == '=' ||
                             iswdigit(lexer->lookahead)))) {
            if (lexer->lookahead == '\\' && !glob_suffix) {
                advance(lexer);
                if ((iswspace(lexer->lookahead) || lexer->lookahead == '"') && lexer->lookahead != '\r' &&
                    lexer->lookahead != '\n') {
                    advance(lexer);
                } else {
                    return false;
                }
            }

            if (lexer->lookahead == ')' && scanner->last_glob_paren_depth == 0) {
                lexer->mark_end(lexer);
                advance(lexer);

                if (iswspace(lexer->lookahead)) {
                    return false;
                }
            }

            lexer->mark_end(lexer);
            const bool has_glob = glob_suffix || !iswalpha(lexer->lookahead);
            if (lexer->lookahead != '[' && lexer->lookahead != '\\') {
                // no esac
                if (lexer->lookahead == 'e') {
                    lexer->mark_end(lexer);
                    advance(lexer);
                    if (lexer->lookahead == 's') {
                        advance(lexer);
                        if (lexer->lookahead == 'a') {
                            advance(lexer);
                            if (lexer->lookahead == 'c') {
                                advance(lexer);
                                if (iswspace(lexer->lookahead)) {
                                    return false;
                                }
                            }
                        }
                    }
                } else {
                    advance(lexer);
                }
            }

            // -\w is just a word, find something else special
            if (lexer->lookahead == '-') {
                lexer->mark_end(lexer);
                advance(lexer);
                while (iswalnum(lexer->lookahead)) {
                    advance(lexer);
                }

                if (lexer->lookahead == ')' || lexer->lookahead == '\\' || lexer->lookahead == '.') {
                    return false;
                }
                lexer->mark_end(lexer);
            }

            // case item -) or *)
            if (lexer->lookahead == ')' && scanner->last_glob_paren_depth == 0) {
                lexer->mark_end(lexer);
                advance(lexer);
                if (iswspace(lexer->lookahead)) {
                    lexer->result_symbol = EXTGLOB_PATTERN;
                    return has_glob;
                }
            }

            if (iswspace(lexer->lookahead)) {
                lexer->mark_end(lexer);
                lexer->result_symbol = EXTGLOB_PATTERN;
                scanner->last_glob_paren_depth = 0;
                return true;
            }

            if (lexer->lookahead == '$') {
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead == '{' || lexer->lookahead == '(' || lexer->lookahead == '\'') {
                    lexer->result_symbol = EXTGLOB_PATTERN;
                    return true;
                }
            }

            if (lexer->lookahead == '|') {
                lexer->mark_end(lexer);
                advance(lexer);
                lexer->result_symbol = EXTGLOB_PATTERN;
                return true;
            }

            if (!iswalnum(lexer->lookahead) && lexer->lookahead != '(' && lexer->lookahead != '"' &&
                lexer->lookahead != '[' && lexer->lookahead != '?' && lexer->lookahead != '/' &&
                lexer->lookahead != '\\' && lexer->lookahead != '_' && lexer->lookahead != '*' &&
                !(glob_suffix && (lexer->lookahead == '\'' || lexer->lookahead == '='))) {
                return false;
            }

            return scan_glob_tail(scanner, lexer, has_glob);
        }
        scanner->last_glob_paren_depth = 0;

        return false;
    }

expansion_word:
    if (valid_symbols[EXPANSION_WORD]) {
        if (!valid_symbols[CLOSING_BRACE] && (lexer->lookahead == '<' || lexer->lookahead == '>')) {
            advance(lexer);
            if (lexer->lookahead == '(') {
                return false;
            }
            while (!lexer->eof(lexer) && lexer->lookahead != '}' && lexer->lookahead != '$' &&
                   lexer->lookahead != '"' && lexer->lookahead != '\'' && lexer->lookahead != '`' &&
                   lexer->lookahead != '\\' && lexer->lookahead != '<' && lexer->lookahead != '>') {
                advance(lexer);
            }
            if (lexer->eof(lexer)) {
                return false;
            }
            lexer->result_symbol = EXPANSION_WORD;
            return true;
        }
        bool advanced_once = false;
        bool advance_once_space = false;
        for (;;) {
            if (lexer->lookahead == '\\') {
                if (!scan_pattern_escape(lexer)) {
                    return false;
                }
                advanced_once = true;
                continue;
            }
            if (lexer->lookahead == '\"') {
                return false;
            }
            if (lexer->lookahead == '$') {
                lexer->mark_end(lexer);
                advance(lexer);
                if (lexer->lookahead == '{' || lexer->lookahead == '(' || lexer->lookahead == '\'' ||
                    iswalnum(lexer->lookahead)) {
                    lexer->result_symbol = EXPANSION_WORD;
                    return advanced_once;
                }
                advanced_once = true;
            }

            if (lexer->lookahead == '}') {
                lexer->mark_end(lexer);
                lexer->result_symbol = EXPANSION_WORD;
                return advanced_once || advance_once_space;
            }

            if (lexer->lookahead == '(' && !(advanced_once || advance_once_space)) {
                lexer->mark_end(lexer);
                advance(lexer);
                while (lexer->lookahead != ')' && !lexer->eof(lexer)) {
                    // if we find a $( or ${ assume this is valid and is
                    // a garbage concatenation of some weird word + an
                    // expansion
                    // I wonder where this can fail
                    if (lexer->lookahead == '$') {
                        lexer->mark_end(lexer);
                        advance(lexer);
                        if (lexer->lookahead == '{' || lexer->lookahead == '(' || lexer->lookahead == '\'' ||
                            iswalnum(lexer->lookahead)) {
                            lexer->result_symbol = EXPANSION_WORD;
                            return advanced_once;
                        }
                        advanced_once = true;
                    } else {
                        advanced_once = advanced_once || !iswspace(lexer->lookahead);
                        advance_once_space = advance_once_space || iswspace(lexer->lookahead);
                        advance(lexer);
                    }
                }
                lexer->mark_end(lexer);
                if (lexer->lookahead == ')') {
                    advanced_once = true;
                    advance(lexer);
                    lexer->mark_end(lexer);
                    if (lexer->lookahead == '}') {
                        return false;
                    }
                } else {
                    return false;
                }
            }

            if (lexer->lookahead == '\'') {
                return false;
            }

            if (lexer->eof(lexer)) {
                return false;
            }
            advanced_once = advanced_once || !iswspace(lexer->lookahead);
            advance_once_space = advance_once_space || iswspace(lexer->lookahead);
            advance(lexer);
        }
    }

brace_start:
    if (valid_symbols[BRACE_START] && !in_error_recovery(valid_symbols)) {
        while (iswspace(lexer->lookahead)) {
            skip(lexer);
        }

        if (lexer->lookahead != '{') {
            return false;
        }

        advance(lexer);
        lexer->mark_end(lexer);

        while (isdigit(lexer->lookahead)) {
            advance(lexer);
        }

        if (lexer->lookahead != '.') {
            return false;
        }
        advance(lexer);

        if (lexer->lookahead != '.') {
            return false;
        }
        advance(lexer);

        while (isdigit(lexer->lookahead)) {
            advance(lexer);
        }

        if (lexer->lookahead != '}') {
            return false;
        }

        lexer->result_symbol = BRACE_START;
        return true;
    }

    return false;
}

void *tree_sitter_bash_external_scanner_create() {
    Scanner *scanner = calloc(1, sizeof(Scanner));
    array_init(&scanner->heredocs);
    return scanner;
}

bool tree_sitter_bash_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    Scanner *scanner = (Scanner *)payload;
    return scan(scanner, lexer, valid_symbols);
}

unsigned tree_sitter_bash_external_scanner_serialize(void *payload, char *state) {
    Scanner *scanner = (Scanner *)payload;
    return serialize(scanner, state);
}

void tree_sitter_bash_external_scanner_deserialize(void *payload, const char *state, unsigned length) {
    Scanner *scanner = (Scanner *)payload;
    deserialize(scanner, state, length);
}

void tree_sitter_bash_external_scanner_destroy(void *payload) {
    Scanner *scanner = (Scanner *)payload;
    trim_heredocs(scanner, 0);
    array_delete(&scanner->heredocs);
    free(scanner);
}
