#include "tree_sitter/parser.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wctype.h>

enum TokenType {
    BLOCK_COMMENT,
    RAW_STR_PART,
    RAW_STR_CONTINUING_INDICATOR,
    RAW_STR_END_PART,
    IMPLICIT_SEMI,
    EXPLICIT_SEMI,
    ARROW_OPERATOR,
    DOT_OPERATOR,
    CONJUNCTION_OPERATOR,
    DISJUNCTION_OPERATOR,
    NIL_COALESCING_OPERATOR,
    DOUBLE_OPTIONAL,
    EQUAL_SIGN,
    EQ_EQ,
    PLUS_THEN_WS,
    MINUS_THEN_WS,
    BANG,
    THROWS_KEYWORD,
    RETHROWS_KEYWORD,
    DEFAULT_KEYWORD,
    WHERE_KEYWORD,
    ELSE_KEYWORD,
    CATCH_KEYWORD,
    AS_KEYWORD,
    AS_QUEST,
    AS_BANG,
    ASYNC_KEYWORD,
    CUSTOM_OPERATOR,
    HASH_SYMBOL,
    DIRECTIVE_IF,
    DIRECTIVE_ELSEIF,
    DIRECTIVE_ELSE,
    DIRECTIVE_ENDIF,
    FAKE_TRY_BANG,
    SPACED_IMPORT_DOT,
    IMPORT_PATH_COMMENT,
    STRING_INTERPOLATION,
    BARE_REGEX,
    EXTENDED_REGEX,
    CLOSURE_LABEL,
    STAR_THEN_WS,
    KEY_PATH_POSTFIX_DOT,
    POSTFIX_OPERATOR,
    PAIR_INFIX,
    TOKEN_COUNT
};

static_assert(TOKEN_COUNT <= 64, "operator suppressors use a 64-bit mask");

#define OPERATOR_COUNT 21

/// Identifies fixed operators by their position in the shared lookup tables.
enum OperatorIndex {
    /// Identifies the arrow operator.
    OPERATOR_INDEX_ARROW,
    /// Identifies the dot operator.
    OPERATOR_INDEX_DOT,
    /// Identifies the conjunction operator.
    OPERATOR_INDEX_CONJUNCTION,
    /// Identifies the disjunction operator.
    OPERATOR_INDEX_DISJUNCTION,
    /// Identifies the nil-coalescing operator.
    OPERATOR_INDEX_NIL_COALESCING,
    /// Identifies the assignment operator.
    OPERATOR_INDEX_EQUAL_SIGN,
    /// Identifies the equality operator.
    OPERATOR_INDEX_EQUALITY,
    /// Identifies the whitespace-sensitive plus operator.
    OPERATOR_INDEX_PLUS_THEN_WHITESPACE,
    /// Identifies the whitespace-sensitive minus operator.
    OPERATOR_INDEX_MINUS_THEN_WHITESPACE,
    /// Identifies the bang operator.
    OPERATOR_INDEX_BANG,
    /// Identifies the throws keyword.
    OPERATOR_INDEX_THROWS,
    /// Identifies the rethrows keyword.
    OPERATOR_INDEX_RETHROWS,
    /// Identifies the default keyword.
    OPERATOR_INDEX_DEFAULT,
    /// Identifies the where keyword.
    OPERATOR_INDEX_WHERE,
    /// Identifies the else keyword.
    OPERATOR_INDEX_ELSE,
    /// Identifies the catch keyword.
    OPERATOR_INDEX_CATCH,
    /// Identifies the as keyword.
    OPERATOR_INDEX_AS,
    /// Identifies the conditional cast operator.
    OPERATOR_INDEX_AS_QUESTION,
    /// Identifies the forced cast operator.
    OPERATOR_INDEX_AS_BANG,
    /// Identifies the async keyword.
    OPERATOR_INDEX_ASYNC,
    OPERATOR_INDEX_STAR_THEN_WHITESPACE
};

const char* OPERATORS[OPERATOR_COUNT] = {
    "->",
    ".",
    "&&",
    "||",
    "??",
    "=",
    "==",
    "+",
    "-",
    "!",
    "throws",
    "rethrows",
    "default",
    "where",
    "else",
    "catch",
    "as",
    "as?",
    "as!",
    "async",
    "*"
};

enum IllegalTerminatorGroup {
    ALPHANUMERIC,
    OPERATOR_SYMBOLS,
    OPERATOR_OR_DOT,
    NON_WHITESPACE
};

const enum IllegalTerminatorGroup OP_ILLEGAL_TERMINATORS[OPERATOR_COUNT] = {
    OPERATOR_SYMBOLS, // ->
    OPERATOR_OR_DOT,  // .
    OPERATOR_SYMBOLS, // &&
    OPERATOR_SYMBOLS, // ||
    OPERATOR_SYMBOLS, // ??
    OPERATOR_SYMBOLS, // =
    OPERATOR_SYMBOLS, // ==
    NON_WHITESPACE,   // +
    NON_WHITESPACE,   // -
    OPERATOR_SYMBOLS, // !
    ALPHANUMERIC,     // throws
    ALPHANUMERIC,     // rethrows
    ALPHANUMERIC,     // default
    ALPHANUMERIC,     // where
    ALPHANUMERIC,     // else
    ALPHANUMERIC,     // catch
    ALPHANUMERIC,     // as
    OPERATOR_SYMBOLS, // as?
    OPERATOR_SYMBOLS, // as!
    ALPHANUMERIC,     // async
    NON_WHITESPACE,
};

const enum TokenType OP_SYMBOLS[OPERATOR_COUNT] = {
    ARROW_OPERATOR,
    DOT_OPERATOR,
    CONJUNCTION_OPERATOR,
    DISJUNCTION_OPERATOR,
    NIL_COALESCING_OPERATOR,
    EQUAL_SIGN,
    EQ_EQ,
    PLUS_THEN_WS,
    MINUS_THEN_WS,
    BANG,
    THROWS_KEYWORD,
    RETHROWS_KEYWORD,
    DEFAULT_KEYWORD,
    WHERE_KEYWORD,
    ELSE_KEYWORD,
    CATCH_KEYWORD,
    AS_KEYWORD,
    AS_QUEST,
    AS_BANG,
    ASYNC_KEYWORD,
    STAR_THEN_WS
};

const uint64_t OP_SYMBOL_SUPPRESSOR[OPERATOR_COUNT] = {
    0, // ARROW_OPERATOR,
    0, // DOT_OPERATOR,
    0, // CONJUNCTION_OPERATOR,
    0, // DISJUNCTION_OPERATOR,
    0, // NIL_COALESCING_OPERATOR,
    0, // EQUAL_SIGN,
    0, // EQ_EQ,
    0, // PLUS_THEN_WS,
    0, // MINUS_THEN_WS,
    1ULL << FAKE_TRY_BANG, // BANG,
        0, // THROWS_KEYWORD,
        0, // RETHROWS_KEYWORD,
        0, // DEFAULT_KEYWORD,
        0, // WHERE_KEYWORD,
        0, // ELSE_KEYWORD,
        0, // CATCH_KEYWORD,
        0, // AS_KEYWORD,
        0, // AS_QUEST,
        0, // AS_BANG,
        0, // ASYNC_KEYWORD,
        0,
};

#define RESERVED_OP_COUNT 30

const char* RESERVED_OPS[RESERVED_OP_COUNT] = {
    "/",
    "=",
    "-",
    "+",
    "!",
    "*",
    "%",
    "<",
    ">",
    "&",
    "|",
    "^",
    "?",
    "~",
    ".",
    "->",
    "/*",
    "*/",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    ">>",
    "<<",
    "++",
    "--",
    "===",
    "...",
    "..<"
};

static bool is_cross_semi_token(enum TokenType op) {
    switch(op) {
    case ARROW_OPERATOR:
    case DOT_OPERATOR:
    case EQUAL_SIGN:
    case EQ_EQ:
    case PLUS_THEN_WS:
    case MINUS_THEN_WS:
    case STAR_THEN_WS:
    case THROWS_KEYWORD:
    case RETHROWS_KEYWORD:
    case DEFAULT_KEYWORD:
    case WHERE_KEYWORD:
    case ELSE_KEYWORD:
    case CATCH_KEYWORD:
    case AS_KEYWORD:
    case AS_QUEST:
    case AS_BANG:
    case ASYNC_KEYWORD:
    case CUSTOM_OPERATOR:
        return true;
    case BANG:
    default:
        return false;
    }
}

#define NON_CONSUMING_CROSS_SEMI_CHAR_COUNT 8
const uint32_t NON_CONSUMING_CROSS_SEMI_CHARS[NON_CONSUMING_CROSS_SEMI_CHAR_COUNT] = {
    '?', ':', '{', '&', '|', '^', '<', '>'
};

/**
 * All possible results of having performed some sort of parsing.
 *
 * A parser can return a result along two dimensions:
 * 1. Should the scanner continue trying to find another result?
 * 2. Was some result produced by this parsing attempt?
 *
 * These are flattened into a single enum together. When the function returns one of the `TOKEN_FOUND` cases, it
 * will always populate its `symbol_result` field. When it returns one of the `STOP_PARSING` cases, callers should
 * immediately return (with the value, if there is one).
 */
enum ParseDirective {
    CONTINUE_PARSING_NOTHING_FOUND,
    CONTINUE_PARSING_TOKEN_FOUND,
    CONTINUE_PARSING_SLASH_CONSUMED,
    STOP_PARSING_TOKEN_FOUND,
    STOP_PARSING_END_OF_FILE
};

struct CommentBoundary {
    uint32_t end_column;
    uint32_t semi_column;
};

#define MAX_RAW_DEPTH ((TREE_SITTER_SERIALIZATION_BUFFER_SIZE - sizeof(struct CommentBoundary)) / sizeof(uint32_t))

struct ScannerState {
    uint32_t raw_delimiters[MAX_RAW_DEPTH];
    unsigned raw_depth;
    struct CommentBoundary comment;
};

void *tree_sitter_swift_external_scanner_create() {
    void *payload = calloc(1, sizeof(struct ScannerState));
    if (!payload) {
        fprintf(stderr, "tree-sitter-swift: out of memory allocating scanner state\n");
        exit(1);
    }
    return payload;
}

void tree_sitter_swift_external_scanner_destroy(void *payload) {
    free(payload);
}

void tree_sitter_swift_external_scanner_reset(void *payload) {
    struct ScannerState *state = payload;
    state->raw_depth = 0;
    state->comment = (struct CommentBoundary){0};
}

unsigned tree_sitter_swift_external_scanner_serialize(void *payload, char *buffer) {
    const struct ScannerState *state = payload;
    unsigned raw_bytes = state->raw_depth * sizeof(uint32_t);
    memcpy(buffer, &state->comment, sizeof(state->comment));
    memcpy(buffer + sizeof(state->comment), state->raw_delimiters, raw_bytes);
    return sizeof(state->comment) + raw_bytes;
}

void tree_sitter_swift_external_scanner_deserialize(
    void *payload,
    const char *buffer,
    unsigned length
) {
    struct ScannerState *state = payload;
    tree_sitter_swift_external_scanner_reset(state);
    if (length < sizeof(state->comment) || length > TREE_SITTER_SERIALIZATION_BUFFER_SIZE ||
        length % sizeof(uint32_t) != 0) {
        return;
    }
    memcpy(&state->comment, buffer, sizeof(state->comment));
    unsigned raw_bytes = length - sizeof(state->comment);
    memcpy(state->raw_delimiters, buffer + sizeof(state->comment), raw_bytes);
    state->raw_depth = raw_bytes / sizeof(uint32_t);
}

static void advance(TSLexer *lexer) {
    lexer->advance(lexer, false);
}

static bool should_treat_as_wspace(int32_t character) {
    return iswspace(character) || (((int32_t) ';') == character);
}

static bool any_reserved_ops(uint8_t *encountered_reserved_ops) {
    for (int op_idx = 0; op_idx < RESERVED_OP_COUNT; op_idx++) {
        if (encountered_reserved_ops[op_idx] == 2) {
            return true;
        }
    }

    return false;
}

static bool is_legal_custom_operator(
    int32_t char_idx,
    int32_t first_char,
    int32_t cur_char
) {
    bool is_first_char = !char_idx;
    switch (cur_char) {
    case '=':
    case '-':
    case '+':
    case '!':
    case '%':
    case '<':
    case '>':
    case '&':
    case '|':
    case '^':
    case '?':
    case '~':
        return true;
    case '.':
        // Grammar allows `.` for any operator that starts with `.`
        return is_first_char || first_char == '.';
    case '*':
    case '/':
        // Not listed in the grammar, but `/*` and `//` can't be the start of an operator since they start comments
        return char_idx != 1 || first_char != '/';
    default:
        if (
            (cur_char >= 0x00A1 && cur_char <= 0x00A7) ||
            (cur_char == 0x00A9) ||
            (cur_char == 0x00AB) ||
            (cur_char == 0x00AC) ||
            (cur_char == 0x00AE) ||
            (cur_char >= 0x00B0 && cur_char <= 0x00B1) ||
            (cur_char == 0x00B6) ||
            (cur_char == 0x00BB) ||
            (cur_char == 0x00BF) ||
            (cur_char == 0x00D7) ||
            (cur_char == 0x00F7) ||
            (cur_char >= 0x2016 && cur_char <= 0x2017) ||
            (cur_char >= 0x2020 && cur_char <= 0x2027) ||
            (cur_char >= 0x2030 && cur_char <= 0x203E) ||
            (cur_char >= 0x2041 && cur_char <= 0x2053) ||
            (cur_char >= 0x2055 && cur_char <= 0x205E) ||
            (cur_char >= 0x2190 && cur_char <= 0x23FF) ||
            (cur_char >= 0x2500 && cur_char <= 0x2775) ||
            (cur_char >= 0x2794 && cur_char <= 0x2BFF) ||
            (cur_char >= 0x2E00 && cur_char <= 0x2E7F) ||
            (cur_char >= 0x3001 && cur_char <= 0x3003) ||
            (cur_char >= 0x3008 && cur_char <= 0x3020) ||
            (cur_char == 0x3030)
        ) {
            return true;
        } else if (
            (cur_char >= 0x0300 && cur_char <= 0x036f) ||
            (cur_char >= 0x1DC0 && cur_char <= 0x1DFF) ||
            (cur_char >= 0x20D0 && cur_char <= 0x20FF) ||
            (cur_char >= 0xFE00 && cur_char <= 0xFE0F) ||
            (cur_char >= 0xFE20 && cur_char <= 0xFE2F) ||
            (cur_char >= 0xE0100 && cur_char <= 0xE01EF)
        ) {
            return !is_first_char;
        } else {
            return false;
        }
    }
}

static bool is_identifier_head(int32_t ch) {
    return ch == '_' || iswalpha(ch) ||
        (ch >= 0x80 && !iswspace(ch) && !is_legal_custom_operator(0, ch, ch));
}

/// Collects valid fixed operators that can begin with the character.
static uint32_t collect_fixed_operator_candidates(
    int32_t character,
    const bool *valid_symbols,
    uint8_t *candidates
) {
    uint32_t count = 0;
    switch (character) {
    case '-':
        if (valid_symbols[ARROW_OPERATOR]) {
            candidates[count++] = OPERATOR_INDEX_ARROW;
        }
        if (valid_symbols[MINUS_THEN_WS]) {
            candidates[count++] = OPERATOR_INDEX_MINUS_THEN_WHITESPACE;
        }
        break;
    case '.':
        if (valid_symbols[DOT_OPERATOR]) {
            candidates[count++] = OPERATOR_INDEX_DOT;
        }
        break;
    case '&':
        if (valid_symbols[CONJUNCTION_OPERATOR]) {
            candidates[count++] = OPERATOR_INDEX_CONJUNCTION;
        }
        break;
    case '|':
        if (valid_symbols[DISJUNCTION_OPERATOR]) {
            candidates[count++] = OPERATOR_INDEX_DISJUNCTION;
        }
        break;
    case '?':
        if (
            valid_symbols[NIL_COALESCING_OPERATOR] ||
            valid_symbols[DOUBLE_OPTIONAL]
        ) {
            candidates[count++] = OPERATOR_INDEX_NIL_COALESCING;
        }
        break;
    case '=':
        if (valid_symbols[EQUAL_SIGN]) {
            candidates[count++] = OPERATOR_INDEX_EQUAL_SIGN;
        }
        if (valid_symbols[EQ_EQ]) {
            candidates[count++] = OPERATOR_INDEX_EQUALITY;
        }
        break;
    case '*':
        if (valid_symbols[STAR_THEN_WS] && !valid_symbols[FAKE_TRY_BANG]) {
            candidates[count++] = OPERATOR_INDEX_STAR_THEN_WHITESPACE;
        }
        break;
    case '+':
        if (valid_symbols[PLUS_THEN_WS]) {
            candidates[count++] = OPERATOR_INDEX_PLUS_THEN_WHITESPACE;
        }
        break;
    case '!':
        if (valid_symbols[BANG]) {
            candidates[count++] = OPERATOR_INDEX_BANG;
        }
        break;
    case 't':
        if (valid_symbols[THROWS_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_THROWS;
        }
        break;
    case 'r':
        if (valid_symbols[RETHROWS_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_RETHROWS;
        }
        break;
    case 'd':
        if (valid_symbols[DEFAULT_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_DEFAULT;
        }
        break;
    case 'w':
        if (valid_symbols[WHERE_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_WHERE;
        }
        break;
    case 'e':
        if (valid_symbols[ELSE_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_ELSE;
        }
        break;
    case 'c':
        if (valid_symbols[CATCH_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_CATCH;
        }
        break;
    case 'a':
        if (valid_symbols[AS_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_AS;
        }
        if (valid_symbols[AS_QUEST]) {
            candidates[count++] = OPERATOR_INDEX_AS_QUESTION;
        }
        if (valid_symbols[AS_BANG]) {
            candidates[count++] = OPERATOR_INDEX_AS_BANG;
        }
        if (valid_symbols[ASYNC_KEYWORD]) {
            candidates[count++] = OPERATOR_INDEX_ASYNC;
        }
        break;
    default:
        break;
    }
    return count;
}

static bool has_right_space(int32_t ch) {
    return !ch || iswspace(ch) || ch == ')' || ch == ']' ||
        ch == '}' || ch == ',' || ch == ';' || ch == ':';
}

static bool eat_operators(
    TSLexer *lexer,
    const bool *valid_symbols,
    bool mark_end,
    bool token_is_immediate,
    const int32_t prior_char,
    enum TokenType *symbol_result
) {
    int32_t first_char = prior_char ? prior_char : lexer->lookahead;
    bool possible_custom_operator = valid_symbols[CUSTOM_OPERATOR] &&
                                    is_legal_custom_operator(0, first_char, first_char);
    uint8_t possible_operators[4];
    uint32_t possible_operator_count = collect_fixed_operator_candidates(
                                           first_char,
                                           valid_symbols,
                                           possible_operators
                                       );
    if (possible_operator_count == 0 && !possible_custom_operator) {
        return false;
    }

    uint8_t reserved_operators[RESERVED_OP_COUNT];
    if (possible_custom_operator) {
        for (int op_idx = 0; op_idx < RESERVED_OP_COUNT; op_idx++) {
            reserved_operators[op_idx] = RESERVED_OPS[op_idx][0] == first_char;
        }
    }

    int32_t last_examined_char = first_char;

    int32_t str_idx = prior_char ? 1 : 0;
    int32_t full_match = -1;
    while(true) {
        uint32_t candidate_idx = 0;
        while (candidate_idx < possible_operator_count) {
            int op_idx = possible_operators[candidate_idx];

            if (OPERATORS[op_idx][str_idx] == '\0') {
                // Make sure that the operator is allowed to have the next character as its lookahead.
                enum IllegalTerminatorGroup illegal_terminators = OP_ILLEGAL_TERMINATORS[op_idx];
                switch (lexer->lookahead) {
                // See "Operators":
                // https://docs.swift.org/swift-book/ReferenceManual/LexicalStructure.html#ID418
                case '/':
                case '=':
                case '-':
                case '+':
                case '!':
                case '*':
                case '%':
                case '<':
                case '>':
                case '&':
                case '|':
                case '^':
                case '?':
                case '~':
                    if (illegal_terminators == OPERATOR_SYMBOLS) {
                        break;
                    } // Otherwise, intentionally fall through to the OPERATOR_OR_DOT case
                // fall through
                case '.':
                    if (illegal_terminators == OPERATOR_OR_DOT) {
                        break;
                    } // Otherwise, fall through to DEFAULT which checks its groups directly
                // fall through
                default:
                    if (iswalnum(lexer->lookahead) && illegal_terminators == ALPHANUMERIC) {
                        break;
                    }

                    if (!iswspace(lexer->lookahead) && illegal_terminators == NON_WHITESPACE) {
                        break;
                    }

                    full_match = op_idx;
                    if (mark_end) {
                        lexer->mark_end(lexer);
                    }
                }

                possible_operator_count -= 1;
                possible_operators[candidate_idx] = possible_operators[possible_operator_count];
                continue;
            }

            if (OPERATORS[op_idx][str_idx] != lexer->lookahead) {
                possible_operator_count -= 1;
                possible_operators[candidate_idx] = possible_operators[possible_operator_count];
                continue;
            }

            candidate_idx += 1;
        }

        if (possible_custom_operator) {
            for (int op_idx = 0; op_idx < RESERVED_OP_COUNT; op_idx++) {
                if (!reserved_operators[op_idx]) {
                    continue;
                }

                if (RESERVED_OPS[op_idx][str_idx] == '\0') {
                    reserved_operators[op_idx] = 0;
                    continue;
                }

                if (RESERVED_OPS[op_idx][str_idx] != lexer->lookahead) {
                    reserved_operators[op_idx] = 0;
                    continue;
                }

                if (RESERVED_OPS[op_idx][str_idx + 1] == '\0') {
                    reserved_operators[op_idx] = 2;
                    continue;
                }
            }
        }

        possible_custom_operator = possible_custom_operator && is_legal_custom_operator(
                                       str_idx,
                                       first_char,
                                       lexer->lookahead
                                   );

        uint32_t encountered_ops = possible_operator_count;
        if (encountered_ops == 0) {
            if (!possible_custom_operator) {
                break;
            } else if (mark_end && full_match == -1) {
                lexer->mark_end(lexer);
            }
        }

        last_examined_char = lexer->lookahead;
        lexer->advance(lexer, false);
        str_idx += 1;

        if (encountered_ops == 0 && !is_legal_custom_operator(
                    str_idx,
                    first_char,
                    lexer->lookahead
                )) {
            break;
        }
    }

    if (full_match != -1) {
        // We have a match -- first see if that match has a symbol that suppresses it. For example, in `try!`, we do not
        // want to emit the `!` as a symbol in our scanner, because we want the parser to have the chance to parse it as
        // an immediate token.
        uint64_t suppressing_symbols = OP_SYMBOL_SUPPRESSOR[full_match];
        if (suppressing_symbols) {
            for (uint64_t suppressor = 0; suppressor < TOKEN_COUNT; suppressor++) {
                if (!(suppressing_symbols & 1ULL << suppressor)) {
                    continue;
                }

                // The suppressing symbol is valid in this position, so skip it.
                if (valid_symbols[suppressor]) {
                    return false;
                }
            }
        }
        enum TokenType matched_symbol = OP_SYMBOLS[full_match];
        if (matched_symbol == STAR_THEN_WS && token_is_immediate) {
            return false;
        }
        if (
            matched_symbol == NIL_COALESCING_OPERATOR &&
            valid_symbols[DOUBLE_OPTIONAL]
        ) {
            if (!token_is_immediate && !valid_symbols[NIL_COALESCING_OPERATOR]) {
                return false;
            }
            matched_symbol = token_is_immediate
                             ? DOUBLE_OPTIONAL
                             : NIL_COALESCING_OPERATOR;
        }
        *symbol_result = matched_symbol;
        return true;
    }

    if (valid_symbols[PAIR_INFIX] && !valid_symbols[FAKE_TRY_BANG] &&
        (first_char == '+' || first_char == '-') && str_idx == 2 &&
        last_examined_char == first_char && token_is_immediate != has_right_space(lexer->lookahead) &&
        !(token_is_immediate && lexer->lookahead == '.')) {
        if (mark_end) {
            lexer->mark_end(lexer);
        }
        *symbol_result = PAIR_INFIX;
        return true;
    }
    if (possible_custom_operator && !any_reserved_ops(reserved_operators)) {
        bool generic_start = last_examined_char == '<' && valid_symbols[EQ_EQ] &&
            valid_symbols[EQUAL_SIGN] && !valid_symbols[DOT_OPERATOR] &&
            (is_identifier_head(lexer->lookahead) || lexer->lookahead == '`');
        if (mark_end && !generic_start) {
            lexer->mark_end(lexer);
        }
        *symbol_result = CUSTOM_OPERATOR;
        return true;
    }

    return false;
}

static enum ParseDirective eat_comment(TSLexer *lexer) {
    if (lexer->lookahead != '/') {
        return CONTINUE_PARSING_NOTHING_FOUND;
    }

    advance(lexer);

    if (lexer->lookahead != '*') {
        return CONTINUE_PARSING_SLASH_CONSUMED;
    }

    advance(lexer);

    bool after_star = false;
    unsigned nesting_depth = 1;
    for (;;) {
        switch (lexer->lookahead) {
        case '\0':
            return STOP_PARSING_END_OF_FILE;
        case '*':
            advance(lexer);
            after_star = true;
            break;
        case '/':
            if (after_star) {
                advance(lexer);
                after_star = false;
                nesting_depth--;
                if (nesting_depth == 0) {
                    return STOP_PARSING_TOKEN_FOUND;
                }
            } else {
                advance(lexer);
                after_star = false;
                if (lexer->lookahead == '*') {
                    nesting_depth++;
                    advance(lexer);
                }
            }
            break;
        default:
            advance(lexer);
            after_star = false;
            break;
        }
    }
}

static bool is_line_break(int32_t ch) {
    return ch == '\n' || ch == '\r';
}

static bool non_consuming_continuation(int32_t ch, const bool *valid_symbols) {
    for (int i = 0; i < NON_CONSUMING_CROSS_SEMI_CHAR_COUNT; i++) {
        if (NON_CONSUMING_CROSS_SEMI_CHARS[i] == (uint32_t)ch) {
            return true;
        }
    }
    return ch == '#' && valid_symbols[HASH_SYMBOL] && valid_symbols[DIRECTIVE_IF] &&
        !valid_symbols[DEFAULT_KEYWORD];
}

static enum TokenType find_possible_compiler_directive(TSLexer *lexer) {
    char name[sizeof("elseif")];
    size_t length = 0;
    while (is_identifier_head(lexer->lookahead) || iswdigit(lexer->lookahead)) {
        if (length == sizeof(name) - 1 || lexer->lookahead > 0x7f) {
            return HASH_SYMBOL;
        }
        name[length++] = (char)lexer->lookahead;
        advance(lexer);
    }
    name[length] = '\0';
    if (strcmp(name, "if") == 0) return DIRECTIVE_IF;
    if (strcmp(name, "else") == 0) return DIRECTIVE_ELSE;
    if (strcmp(name, "elseif") == 0) return DIRECTIVE_ELSEIF;
    if (strcmp(name, "endif") == 0) return DIRECTIVE_ENDIF;
    return HASH_SYMBOL;
}

static enum TokenType newline_before_hash(TSLexer *lexer, const bool *valid_symbols) {
    advance(lexer);
    enum TokenType token = find_possible_compiler_directive(lexer);
    return token != HASH_SYMBOL && valid_symbols[token] ? token : IMPLICIT_SEMI;
}

static enum ParseDirective look_past_inline_trivia(TSLexer *lexer) {
    enum ParseDirective comment;
    do {
        while (iswspace(lexer->lookahead) && !is_line_break(lexer->lookahead)) {
            advance(lexer);
        }
        comment = eat_comment(lexer);
    } while (comment == STOP_PARSING_TOKEN_FOUND);
    return comment;
}

static bool look_past_label_trivia(TSLexer *lexer) {
    for (;;) {
        enum ParseDirective comment = look_past_inline_trivia(lexer);
        if (comment == CONTINUE_PARSING_SLASH_CONSUMED && lexer->lookahead == '/') {
            while (lexer->lookahead && !is_line_break(lexer->lookahead)) {
                advance(lexer);
            }
        } else if (comment != CONTINUE_PARSING_NOTHING_FOUND) {
            return false;
        }
        if (!is_line_break(lexer->lookahead)) {
            return true;
        }
        advance(lexer);
    }
}

static bool trailing_closure_label(TSLexer *lexer, int32_t first_char) {
    if (first_char == '`') {
        advance(lexer);
        while (lexer->lookahead && lexer->lookahead != '`' && !is_line_break(lexer->lookahead)) {
            advance(lexer);
        }
        if (lexer->lookahead != '`') {
            return false;
        }
        advance(lexer);
    } else if (is_identifier_head(first_char) || first_char == '$') {
        if (first_char == '$') {
            do {
                advance(lexer);
            } while (lexer->lookahead >= '0' && lexer->lookahead <= '9');
            if (!is_identifier_head(lexer->lookahead)) {
                return false;
            }
        }
        while (iswalnum(lexer->lookahead) || lexer->lookahead == '_' ||
               (lexer->lookahead >= 0x80 && !iswspace(lexer->lookahead))) {
            advance(lexer);
        }
    } else {
        return false;
    }
    if (!look_past_label_trivia(lexer) || lexer->lookahead != ':') {
        return false;
    }
    advance(lexer);
    return look_past_label_trivia(lexer) && lexer->lookahead == '{';
}

static bool needs_semi_after_comment(TSLexer *lexer, const bool *valid_symbols) {
    if (look_past_inline_trivia(lexer) != CONTINUE_PARSING_NOTHING_FOUND) {
        return false;
    }
    int32_t first_char = lexer->lookahead;
    if (!first_char || is_line_break(first_char) || first_char == ';' ||
        non_consuming_continuation(first_char, valid_symbols)) {
        return false;
    }
    if (first_char == '#') {
        return newline_before_hash(lexer, valid_symbols) == IMPLICIT_SEMI;
    }
    enum TokenType op;
    if (eat_operators(lexer, valid_symbols, false, false, '\0', &op)) {
        return !is_cross_semi_token(op);
    }
    return !trailing_closure_label(lexer, first_char);
}

static enum ParseDirective eat_whitespace(
    TSLexer *lexer,
    const bool *valid_symbols,
    enum TokenType *symbol_result
) {
    bool newline = false;
    while (iswspace(lexer->lookahead)) {
        newline |= is_line_break(lexer->lookahead);
        lexer->advance(lexer, true);
        lexer->mark_end(lexer);
    }

    if (!valid_symbols[IMPLICIT_SEMI] || !valid_symbols[EXPLICIT_SEMI]) {
        return CONTINUE_PARSING_NOTHING_FOUND;
    }
    if (lexer->lookahead == ';') {
        advance(lexer);
        lexer->mark_end(lexer);
        *symbol_result = EXPLICIT_SEMI;
        return STOP_PARSING_TOKEN_FOUND;
    }
    if (newline && !non_consuming_continuation(lexer->lookahead, valid_symbols)) {
        if (lexer->lookahead == '#') {
            *symbol_result = newline_before_hash(lexer, valid_symbols);
            if (*symbol_result != IMPLICIT_SEMI) {
                lexer->mark_end(lexer);
            }
            return STOP_PARSING_TOKEN_FOUND;
        }
        *symbol_result = IMPLICIT_SEMI;
        return CONTINUE_PARSING_TOKEN_FOUND;
    }
    return CONTINUE_PARSING_NOTHING_FOUND;
}

#define RAW_MULTILINE (UINT32_C(1) << 31)

static uint32_t quote_run(TSLexer *lexer) {
    uint32_t count = 0;
    while (lexer->lookahead == '"') {
        advance(lexer);
        count++;
    }
    return count;
}

static bool raw_hashes(TSLexer *lexer, uint32_t count) {
    while (count && lexer->lookahead == '#') {
        advance(lexer);
        count--;
    }
    return count == 0;
}

static bool finish_raw_string(TSLexer *lexer) {
    if (lexer->lookahead == '#') {
        return false;
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = RAW_STR_END_PART;
    return true;
}

static bool eat_raw_str_part(TSLexer *lexer, uint32_t delimiter) {
    uint32_t hashes = delimiter & ~RAW_MULTILINE;
    uint32_t quotes = (delimiter & RAW_MULTILINE) ? 3 : 1;
    while (lexer->lookahead) {
        if (lexer->lookahead == '"') {
            if (quote_run(lexer) >= quotes && raw_hashes(lexer, hashes)) {
                return finish_raw_string(lexer);
            }
            continue;
        }
        if (lexer->lookahead != '\\') {
            advance(lexer);
            continue;
        }
        lexer->mark_end(lexer);
        advance(lexer);
        if (!raw_hashes(lexer, hashes)) {
            continue;
        }
        if (lexer->lookahead == '(') {
            lexer->result_symbol = RAW_STR_PART;
            return true;
        }
        if (lexer->lookahead == '"' || lexer->lookahead == '\\') {
            advance(lexer);
        }
    }
    return false;
}

static bool extended_regex(TSLexer *lexer, uint32_t hashes) {
    advance(lexer);
    const bool multiline = lexer->lookahead == '\n' || lexer->lookahead == '\r';
    while (!lexer->eof(lexer)) {
        if (!multiline && (lexer->lookahead == '\n' || lexer->lookahead == '\r')) {
            return false;
        }
        const int32_t c = lexer->lookahead;
        advance(lexer);
        if (c == '\\' && !lexer->eof(lexer)) {
            advance(lexer);
        } else if (c == '/') {
            uint32_t n = 0;
            while (lexer->lookahead == '#') {
                advance(lexer);
                n++;
            }
            if (n >= hashes) {
                lexer->mark_end(lexer);
                lexer->result_symbol = EXTENDED_REGEX;
                return n == hashes;
            }
        }
    }
    return false;
}

static bool start_raw_str_or_directive(struct ScannerState *state, TSLexer *lexer, const bool *valid_symbols) {
    uint32_t hash_count = 0;
    while (lexer->lookahead == '#') {
        hash_count++;
        advance(lexer);
    }
    if (hash_count > 1 && lexer->lookahead == '/' && valid_symbols[EXTENDED_REGEX]) {
        return extended_regex(lexer, hash_count);
    }
    if (lexer->lookahead != '"') {
        if (hash_count != 1) {
            return false;
        }
        lexer->mark_end(lexer);
        enum TokenType token = find_possible_compiler_directive(lexer);
        if (token != HASH_SYMBOL) {
            lexer->mark_end(lexer);
        }
        lexer->result_symbol = token;
        return valid_symbols[token];
    }
    if (!valid_symbols[RAW_STR_PART] || hash_count >= RAW_MULTILINE) {
        return false;
    }

    advance(lexer);
    uint32_t opening = quote_run(lexer);
    if (opening == 2 && is_line_break(lexer->lookahead)) {
        hash_count |= RAW_MULTILINE;
    } else if (opening && raw_hashes(lexer, hash_count)) {
        return finish_raw_string(lexer);
    }
    if (!eat_raw_str_part(lexer, hash_count)) {
        return false;
    }
    if (lexer->result_symbol == RAW_STR_PART) {
        if (state->raw_depth == MAX_RAW_DEPTH) {
            return false;
        }
        state->raw_delimiters[state->raw_depth++] = hash_count;
    }
    return true;
}

static bool resume_raw_str(struct ScannerState *state, TSLexer *lexer) {
    if (!eat_raw_str_part(lexer, state->raw_delimiters[state->raw_depth - 1])) {
        return false;
    }
    if (lexer->result_symbol == RAW_STR_END_PART) {
        state->raw_depth--;
    }
    return true;
}

static bool ends_regex_literal(TSLexer *lexer) {
    int32_t previous = 0;
    while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        if (lexer->lookahead == '/') {
            return previous != ' ' && previous != '\t';
        }
        if (lexer->lookahead == '\\') {
            advance(lexer);
            if (lexer->eof(lexer) || lexer->lookahead == '\n') {
                return false;
            }
            previous = lexer->lookahead == '\t' ? '\t' : '\\';
        } else {
            previous = lexer->lookahead;
        }
        advance(lexer);
    }
    return false;
}

bool tree_sitter_swift_external_scanner_scan(
    void *payload,
    TSLexer *lexer,
    const bool *valid_symbols
) {
    struct ScannerState *state = payload;
    if (valid_symbols[STRING_INTERPOLATION] && !valid_symbols[FAKE_TRY_BANG]) {
        return false;
    }
    struct CommentBoundary boundary = state->comment;
    state->comment = (struct CommentBoundary){0};
    uint32_t pending_column = boundary.semi_column;
    if (pending_column && valid_symbols[IMPLICIT_SEMI] &&
        lexer->get_column(lexer) == pending_column) {
        lexer->mark_end(lexer);
        lexer->result_symbol = IMPLICIT_SEMI;
        return true;
    }
    if (state->raw_depth && valid_symbols[RAW_STR_CONTINUING_INDICATOR] &&
        valid_symbols[RAW_STR_PART] && !valid_symbols[FAKE_TRY_BANG]) {
        return resume_raw_str(state, lexer);
    }

    // Consume any whitespace at the start.
    bool after_comment = boundary.end_column && boundary.end_column == lexer->get_column(lexer);
    bool token_is_immediate = !after_comment && !should_treat_as_wspace(lexer->lookahead);
    enum TokenType ws_result;
    enum ParseDirective ws_directive = eat_whitespace(lexer, valid_symbols, &ws_result);
    if (ws_directive == STOP_PARSING_TOKEN_FOUND) {
        lexer->result_symbol = ws_result;
        return true;
    }

    enum ParseDirective comment = eat_comment(lexer);
    bool has_ws_result = ws_directive == CONTINUE_PARSING_TOKEN_FOUND &&
        comment != CONTINUE_PARSING_SLASH_CONSUMED;
    if (comment == STOP_PARSING_TOKEN_FOUND) {
        bool needs_separator = has_ws_result &&
            (!valid_symbols[DIRECTIVE_IF] || valid_symbols[DEFAULT_KEYWORD]);
        uint8_t candidates[4];
        bool can_label_closure = valid_symbols[CUSTOM_OPERATOR] && !valid_symbols[DOUBLE_OPTIONAL];
        if (needs_separator && !can_label_closure && is_identifier_head(lexer->lookahead) &&
            !collect_fixed_operator_candidates(lexer->lookahead, valid_symbols, candidates)) {
            lexer->result_symbol = IMPLICIT_SEMI;
            return true;
        }

        lexer->mark_end(lexer);
        lexer->result_symbol = BLOCK_COMMENT;
        state->comment.end_column = lexer->get_column(lexer);
        if (valid_symbols[IMPORT_PATH_COMMENT] && !valid_symbols[FAKE_TRY_BANG] &&
            lexer->lookahead == '.') {
            lexer->result_symbol = IMPORT_PATH_COMMENT;
        } else if (needs_separator && needs_semi_after_comment(lexer, valid_symbols)) {
            state->comment.semi_column = state->comment.end_column;
        }
        return true;
    }

    if (comment == STOP_PARSING_END_OF_FILE) {
        return false;
    }
    if (valid_symbols[CLOSURE_LABEL] && !valid_symbols[FAKE_TRY_BANG] &&
        comment == CONTINUE_PARSING_NOTHING_FOUND && lexer->lookahead == '_') {
        advance(lexer);
        lexer->mark_end(lexer);
        if (!iswspace(lexer->lookahead) && lexer->lookahead != '/') {
            return false;
        }
        lexer->result_symbol = CLOSURE_LABEL;
        return look_past_label_trivia(lexer) && (is_identifier_head(lexer->lookahead) || lexer->lookahead == '`');
    }
    if (valid_symbols[KEY_PATH_POSTFIX_DOT] && !valid_symbols[FAKE_TRY_BANG] &&
        comment == CONTINUE_PARSING_NOTHING_FOUND && lexer->lookahead == '.') {
        advance(lexer);
        if (lexer->lookahead == '!' || lexer->lookahead == '?') {
            lexer->mark_end(lexer);
            lexer->result_symbol = KEY_PATH_POSTFIX_DOT;
            return true;
        }
        if (!valid_symbols[DOT_OPERATOR] || is_legal_custom_operator(1, '.', lexer->lookahead)) {
            return false;
        }
        lexer->mark_end(lexer);
        lexer->result_symbol = DOT_OPERATOR;
        return true;
    }
    if (valid_symbols[SPACED_IMPORT_DOT] && !valid_symbols[FAKE_TRY_BANG] &&
        comment == CONTINUE_PARSING_NOTHING_FOUND && lexer->lookahead == '.' &&
        (!token_is_immediate || !valid_symbols[DOT_OPERATOR])) {
        advance(lexer);
        lexer->mark_end(lexer);
        bool separated = iswspace(lexer->lookahead);
        if (lexer->lookahead == '/') {
            advance(lexer);
            separated = lexer->lookahead == '/' || lexer->lookahead == '*';
        }
        if (!separated && !valid_symbols[DOT_OPERATOR]) {
            return false;
        }
        lexer->result_symbol = separated ? SPACED_IMPORT_DOT : DOT_OPERATOR;
        return true;
    }
    // Now consume any operators that might cause our whitespace to be suppressed.
    int32_t first_char = lexer->lookahead;
    enum TokenType operator_result;
    bool saw_operator = eat_operators(
                            lexer,
                            valid_symbols,
                            /* mark_end */ !has_ws_result,
                            token_is_immediate,
                            comment == CONTINUE_PARSING_SLASH_CONSUMED ? '/' : '\0',
                            &operator_result
                        );

    if (saw_operator && operator_result == CUSTOM_OPERATOR && comment == CONTINUE_PARSING_SLASH_CONSUMED &&
        valid_symbols[BARE_REGEX] && !valid_symbols[FAKE_TRY_BANG] && ends_regex_literal(lexer)) {
        return false;
    }
    if (saw_operator && operator_result == CUSTOM_OPERATOR && token_is_immediate &&
        valid_symbols[POSTFIX_OPERATOR] && !valid_symbols[FAKE_TRY_BANG] &&
        has_right_space(lexer->lookahead)) {
        lexer->result_symbol = POSTFIX_OPERATOR;
        return true;
    }
    if (saw_operator && (!has_ws_result || is_cross_semi_token(operator_result))) {
        lexer->result_symbol = operator_result;
        if (has_ws_result) lexer->mark_end(lexer);
        return true;
    }

    if (has_ws_result) {
        if (!saw_operator && trailing_closure_label(lexer, first_char)) {
            return false;
        }
        // Don't `mark_end`, since we may have advanced through some operators.
        lexer->result_symbol = ws_result;
        return true;
    }

    return comment == CONTINUE_PARSING_NOTHING_FOUND && lexer->lookahead == '#' &&
        start_raw_str_or_directive(state, lexer, valid_symbols);
}
