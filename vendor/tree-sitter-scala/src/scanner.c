#include "tree_sitter/alloc.h"
#include "tree_sitter/array.h"
#include "tree_sitter/parser.h"

#include <string.h>

// #define DEBUG

#ifdef DEBUG
#define LOG(...) fprintf(stderr, __VA_ARGS__)
#else
#define LOG(...)
#endif

// Order must mirror the externals array in grammar.js exactly: tree-sitter
// couples the two by index.
enum TokenType {
  AUTOMATIC_SEMICOLON,
  INDENT,
  OUTDENT,
  COMMA_OUTDENT,
  SIMPLE_STRING_START,
  SIMPLE_STRING_MIDDLE,
  SIMPLE_MULTILINE_STRING_START,
  INTERPOLATED_STRING_MIDDLE,
  INTERPOLATED_MULTILINE_STRING_MIDDLE,
  RAW_STRING_START,
  RAW_STRING_MIDDLE,
  RAW_STRING_MULTILINE_MIDDLE,
  SINGLE_LINE_STRING_END,
  MULTILINE_STRING_END,
  ELSE,
  CATCH,
  FINALLY,
  EXTENDS,
  DERIVES,
  WITH,
  BLOCK_COMMENT,
  SUPPRESS_BLOCK_COMMENT,
  ERROR_SENTINEL,
  COLON_EOL,
  POSTFIX_OP,
  POSTFIX_STAR,
  FLOATING_POINT_WITH_SEPARATORS,
  END_KEYWORD,
  // Zero-width, emitted right before a control-tail keyword (catch, finally,
  // else, then, or yield) where the grammar allows one, so construct bodies
  // share one follow column instead of per-keyword ones.
  CONTROL_TAIL_GATE,
  XML_TAG_START,
  ERASED_MODIFIER,
  OPEN_MODIFIER,
  OPAQUE_MODIFIER,
  INFIX_MODIFIER,
  TRACKED_MODIFIER,
  TRANSPARENT_MODIFIER,
  INLINE_MODIFIER,
  INTO_MODIFIER,
  UPDATE_MODIFIER,
  CONSUME_MODIFIER,
  USES,
  OP_LEFT_OR,
  OP_LEFT_XOR,
  OP_LEFT_AND,
  OP_LEFT_EQ,
  OP_LEFT_REL,
  OP_LEFT_COLON,
  OP_LEFT_ADD,
  OP_LEFT_MUL,
  OP_LEFT_OTHER,
  OP_NAME,
  // The right-associative (`:`-tail) and assignment (`=`-tail) operator
  // classes, emitted only for a `/`-run a comment cut short: those spellings
  // have no internal token because the internal run would absorb the
  // comment's `/` into the operator.
  OP_RIGHT_OR,
  OP_RIGHT_XOR,
  OP_RIGHT_AND,
  OP_RIGHT_EQ,
  OP_RIGHT_REL,
  OP_RIGHT_COLON,
  OP_RIGHT_ADD,
  OP_RIGHT_MUL,
  OP_RIGHT_OTHER,
  OP_ASSIGN,
  USING_DIRECTIVE_START,
  CASE_DEFINITION_KEYWORD,
  DEF_SEMICOLON,
  WILDCARD_BOUND_START,
  // A symbolic quote literal `'op` that ends in `/`. The internal regex
  // cannot bound a trailing `/` (no lookahead for a comment opener), so it
  // goes out through this token.
  OP_SYMBOL,
  // A `:` with same-line content after it, as in the `x: T` of a braced
  // typed lambda. The colon that ends its line belongs to the fewer-braces
  // colon argument instead.
  COLON_MID,
  WORD_OPERATOR_EOL,
  NAME_GATE,
  CASE_BODY_INDENT,
  // A `:` whose indented body is empty because an end marker closes it.
  // The grammar's empty-body alternative takes only this token, so a
  // marker-less empty template stays a parse error.
  EMPTY_BODY_COLON,
};

// Mirrors enum TokenType above.
const char* token_name[] = {
  "AUTOMATIC_SEMICOLON",
  "INDENT",
  "OUTDENT",
  "COMMA_OUTDENT",
  "SIMPLE_STRING_START",
  "SIMPLE_STRING_MIDDLE",
  "SIMPLE_MULTILINE_STRING_START",
  "INTERPOLATED_STRING_MIDDLE",
  "INTERPOLATED_MULTILINE_STRING_MIDDLE",
  "RAW_STRING_START",
  "RAW_STRING_MIDDLE",
  "RAW_STRING_MULTILINE_MIDDLE",
  "SINGLE_LINE_STRING_END",
  "MULTILINE_STRING_END",
  "ELSE",
  "CATCH",
  "FINALLY",
  "EXTENDS",
  "DERIVES",
  "WITH",
  "BLOCK_COMMENT",
  "SUPPRESS_BLOCK_COMMENT",
  "ERROR_SENTINEL",
  "COLON_EOL",
  "POSTFIX_OP",
  "POSTFIX_STAR",
  "FLOATING_POINT_WITH_SEPARATORS",
  "END_KEYWORD",
  "CONTROL_TAIL_GATE",
  "XML_TAG_START",
  "ERASED_MODIFIER",
  "OPEN_MODIFIER",
  "OPAQUE_MODIFIER",
  "INFIX_MODIFIER",
  "TRACKED_MODIFIER",
  "TRANSPARENT_MODIFIER",
  "INLINE_MODIFIER",
  "INTO_MODIFIER",
  "UPDATE_MODIFIER",
  "CONSUME_MODIFIER",
  "USES",
  "OP_LEFT_OR",
  "OP_LEFT_XOR",
  "OP_LEFT_AND",
  "OP_LEFT_EQ",
  "OP_LEFT_REL",
  "OP_LEFT_COLON",
  "OP_LEFT_ADD",
  "OP_LEFT_MUL",
  "OP_LEFT_OTHER",
  "OP_NAME",
  "OP_RIGHT_OR",
  "OP_RIGHT_XOR",
  "OP_RIGHT_AND",
  "OP_RIGHT_EQ",
  "OP_RIGHT_REL",
  "OP_RIGHT_COLON",
  "OP_RIGHT_ADD",
  "OP_RIGHT_MUL",
  "OP_RIGHT_OTHER",
  "OP_ASSIGN",
  "USING_DIRECTIVE_START",
  "CASE_DEFINITION_KEYWORD",
  "DEF_SEMICOLON",
  "WILDCARD_BOUND_START",
  "OP_SYMBOL",
  "COLON_MID",
  "WORD_OPERATOR_EOL",
  "NAME_GATE",
  "CASE_BODY_INDENT",
  "EMPTY_BODY_COLON",
};

typedef struct {
  Array(int16_t) indents;
  int16_t last_indentation_size;
  int16_t last_newline_count;
  int16_t last_column;
  // The lookahead at the position last_column names. Two lines can share a
  // column, so the character keeps the saved newline from being recovered at
  // an unrelated position further down.
  int16_t last_char;
  int16_t after_colon_eol;
  // The indentation of the line the current statement starts on, as of the
  // last line break that ended a statement or opened a region. -1 when
  // unknown.
  int16_t statement_indent;
  // Set while a blank-line operand search proves bracket context ahead:
  // the proof consumed the lexer, so the follow-up checks must not
  // re-read it. `nested_operand_ok` is the operand verdict taken at the
  // real operand. Both are cleared when consumed or on the next search.
  int16_t nested_ready;
  int16_t nested_operand_ok;
} Scanner;

void *tree_sitter_scala_external_scanner_create() {
  Scanner *scanner = ts_calloc(1, sizeof(Scanner));
  array_init(&scanner->indents);
  scanner->last_indentation_size = -1;
  scanner->last_column = -1;
  scanner->statement_indent = -1;
  return scanner;
}

void tree_sitter_scala_external_scanner_destroy(void *payload) {
  Scanner *scanner = payload;
  array_delete(&scanner->indents);
  ts_free(scanner);
}

unsigned tree_sitter_scala_external_scanner_serialize(void *payload, char *buffer) {
  Scanner *scanner = (Scanner*)payload;

  if ((scanner->indents.size + 8) * sizeof(int16_t) > TREE_SITTER_SERIALIZATION_BUFFER_SIZE) {
    return 0;
  }

  size_t size = 0;
  memcpy(buffer + size, &scanner->last_indentation_size, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->last_newline_count, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->last_column, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->last_char, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->after_colon_eol, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->statement_indent, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->nested_ready, sizeof(int16_t));
  size += sizeof(int16_t);
  memcpy(buffer + size, &scanner->nested_operand_ok, sizeof(int16_t));
  size += sizeof(int16_t);

  for (unsigned i = 0; i < scanner->indents.size; i++) {
    memcpy(buffer + size, &scanner->indents.contents[i], sizeof(int16_t));
    size += sizeof(int16_t);
  }

  return size;
}

void tree_sitter_scala_external_scanner_deserialize(void *payload, const char *buffer,
                                                    unsigned length) {
  Scanner *scanner = (Scanner*)payload;
  array_clear(&scanner->indents);
  scanner->last_indentation_size = -1;
  scanner->last_column = -1;
  scanner->last_char = 0;
  scanner->last_newline_count = 0;
  scanner->after_colon_eol = 0;
  scanner->statement_indent = -1;
  scanner->nested_ready = 0;
  scanner->nested_operand_ok = 0;

  if (length == 0) {
    return;
  }

  size_t size = 0;

  scanner->last_indentation_size = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  scanner->last_newline_count = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  scanner->last_column = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  scanner->last_char = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  scanner->after_colon_eol = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  scanner->statement_indent = *(int16_t *)&buffer[size];
  size += sizeof(int16_t);
  if (size + 2 * sizeof(int16_t) <= (size_t)length) {
    scanner->nested_ready = *(int16_t *)&buffer[size];
    size += sizeof(int16_t);
    scanner->nested_operand_ok = *(int16_t *)&buffer[size];
    size += sizeof(int16_t);
  }

  unsigned count = (length - (unsigned)size) / sizeof(int16_t);
  if (count > 0) {
    array_reserve(&scanner->indents, count);
    memcpy(scanner->indents.contents, &buffer[size], count * sizeof(int16_t));
    scanner->indents.size = count;
  }
}

// The C locale sets of iswspace, iswalpha and iswalnum, spelled out. No locale
// is ever installed here, and the library calls showed up in the parse profile.
static inline bool is_space(int32_t c) {
  return c == ' ' || (c >= '\t' && c <= '\r');
}

static inline bool is_alpha(int32_t c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

static inline bool is_alnum(int32_t c) {
  return is_alpha(c) || (c >= '0' && c <= '9');
}

static inline bool is_word_start(int32_t c) {
  return is_alpha(c) || c == '_' || c == '$';
}

// True for the non-ASCII math symbols (\p{Sm} minus ASCII) that the grammar
// lexes as operators, mirrored from SM_NONASCII in grammar.js. Everything
// else above ASCII stays a possible identifier start — \p{So} symbols are
// left on the name side, an accepted approximation.
static bool is_unicode_math_op(int32_t c) {
  static const int32_t ranges[][2] = {
      {0x00AC, 0x00AC}, {0x00B1, 0x00B1}, {0x00D7, 0x00D7}, {0x00F7, 0x00F7},
      {0x03F6, 0x03F6}, {0x0606, 0x0608}, {0x2044, 0x2044}, {0x2052, 0x2052},
      {0x207A, 0x207C}, {0x208A, 0x208C}, {0x2118, 0x2118}, {0x2140, 0x2144},
      {0x214B, 0x214B}, {0x2190, 0x2194}, {0x219A, 0x219B}, {0x21A0, 0x21A0},
      {0x21A3, 0x21A3}, {0x21A6, 0x21A6}, {0x21AE, 0x21AE}, {0x21CE, 0x21CF},
      {0x21D2, 0x21D2}, {0x21D4, 0x21D4}, {0x21F4, 0x22FF}, {0x2320, 0x2321},
      {0x237C, 0x237C}, {0x239B, 0x23B3}, {0x23DC, 0x23E1}, {0x25B7, 0x25B7},
      {0x25C1, 0x25C1}, {0x25F8, 0x25FF}, {0x266F, 0x266F}, {0x27C0, 0x27C4},
      {0x27C7, 0x27E5}, {0x27F0, 0x27FF}, {0x2900, 0x2982}, {0x2999, 0x29D7},
      {0x29DC, 0x29FB}, {0x29FE, 0x2AFF}, {0x2B30, 0x2B44}, {0x2B47, 0x2B4C},
      {0xFB29, 0xFB29}, {0xFE62, 0xFE62}, {0xFE64, 0xFE66}, {0xFF0B, 0xFF0B},
      {0xFF1C, 0xFF1E}, {0xFF5C, 0xFF5C}, {0xFF5E, 0xFF5E}, {0xFFE2, 0xFFE2},
      {0xFFE9, 0xFFEC}, {0x10D8E, 0x10D8F}, {0x1CEF0, 0x1CEF0},
      {0x1D6C1, 0x1D6C1}, {0x1D6DB, 0x1D6DB}, {0x1D6FB, 0x1D6FB},
      {0x1D715, 0x1D715}, {0x1D735, 0x1D735}, {0x1D74F, 0x1D74F},
      {0x1D76F, 0x1D76F}, {0x1D789, 0x1D789}, {0x1D7A9, 0x1D7A9},
      {0x1D7C3, 0x1D7C3}, {0x1EEF0, 0x1EEF1}, {0x1F8D0, 0x1F8D8},
  };
  for (size_t i = 0; i < sizeof(ranges) / sizeof(ranges[0]); i++) {
    if (c >= ranges[i][0] && c <= ranges[i][1]) {
      return true;
    }
  }
  return false;
}

static bool nonascii_id_start(int32_t c) {
  return c > 127 && !is_unicode_math_op(c);
}

static inline void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static inline void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

static bool advance_past_blanks(TSLexer *lexer) {
  bool found = false;
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
    advance(lexer);
    found = true;
  }
  return found;
}

// Marks an indent region whose `case` clauses align with their `match`/`catch`
// (Scala 3 same-width case). Such a region also closes on a same-width line
// that is not another `case` clause. The flag is packed into the int16 width.
#define CASE_INDENT_FLAG ((int16_t)0x4000)

// Marks the region of a `case` clause's body (CASE_BODY_INDENT). Like a case
// region, it keeps a leading infix operator only when the operator is deeper
// than the enclosing region, so `|| b` after a `case` body at the width of the
// `match` line continues the `match`.
#define CASE_BODY_FLAG ((int16_t)0x2000)

static inline int16_t indent_width(int16_t entry) {
  return entry == -1 ? -1 : (int16_t)(entry & 0x1FFF);
}

// From anywhere on a line, the column of the next line that isn't blank, or
// -1 at the end of the input. Advances the lexer, so call it after mark_end.
static int16_t next_line_column(TSLexer *lexer) {
  while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
    advance(lexer);
  }
  while (!lexer->eof(lexer)) {
    advance(lexer);  // the '\n'
    advance_past_blanks(lexer);
    if (lexer->lookahead == '\r') {
      advance(lexer);
    }
    if (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
      return (int16_t)lexer->get_column(lexer);
    }
  }
  return -1;
}

// Does a line at `width` sit exactly at the width of a flagged same-width
// case region `prev`? Shared by every close site of such regions.
static inline bool at_case_region_width(int16_t prev, int16_t width) {
  return prev != -1 && (prev & CASE_INDENT_FLAG) && width == indent_width(prev);
}

// ASCII opchars, deliberately without `/`, which could open a comment. An
// operator starting with `/` or a Unicode opchar never takes the external
// layout paths gated on this; the internal operator tokens handle it.
// See: https://www.scala-lang.org/api/3.x/docs/changed-features/operators.html
static bool is_op_char(int32_t c) {
  switch (c) {
    case '!': case '#': case '%': case '&':
    case '*': case '+': case '-': case '<':
    case '=': case '>': case '?': case '@':
    case '\\': case '^': case '|': case '~':
    case ':':
      return true;
    default:
      return false;
  }
}

// The non-ASCII \p{Sm} members — the same set grammar.js spells out as
// SM_NONASCII, kept in sync with it. `\p{So}` beyond this is left to the
// internal regex, which already reads `'op` quotes that do not end in `/`.
static bool is_unicode_op_char(int32_t c) {
  switch (c) {
    case 0x00ac: case 0x00b1: case 0x00d7: case 0x00f7: case 0x03f6:
    case 0x2044: case 0x2052: case 0x2118: case 0x214b: case 0x21a0:
    case 0x21a3: case 0x21a6: case 0x21ae: case 0x21d2: case 0x21d4:
    case 0x237c: case 0x25b7: case 0x25c1: case 0x266f: case 0xfb29:
    case 0xfe62: case 0xff0b: case 0xff5c: case 0xff5e: case 0xffe2:
    case 0x1cef0: case 0x1d6c1: case 0x1d6db: case 0x1d6fb: case 0x1d715:
    case 0x1d735: case 0x1d74f: case 0x1d76f: case 0x1d789: case 0x1d7a9:
    case 0x1d7c3:
      return true;
    default:
      break;
  }
  return (c >= 0x0606 && c <= 0x0608) || (c >= 0x207a && c <= 0x207c) ||
         (c >= 0x208a && c <= 0x208c) || (c >= 0x2140 && c <= 0x2144) ||
         (c >= 0x2190 && c <= 0x2194) || (c >= 0x219a && c <= 0x219b) ||
         (c >= 0x21ce && c <= 0x21cf) || (c >= 0x21f4 && c <= 0x22ff) ||
         (c >= 0x2320 && c <= 0x2321) || (c >= 0x239b && c <= 0x23b3) ||
         (c >= 0x23dc && c <= 0x23e1) || (c >= 0x25f8 && c <= 0x25ff) ||
         (c >= 0x27c0 && c <= 0x27c4) || (c >= 0x27c7 && c <= 0x27e5) ||
         (c >= 0x27f0 && c <= 0x27ff) || (c >= 0x2900 && c <= 0x2982) ||
         (c >= 0x2999 && c <= 0x29d7) || (c >= 0x29dc && c <= 0x29fb) ||
         (c >= 0x29fe && c <= 0x2aff) || (c >= 0x2b30 && c <= 0x2b44) ||
         (c >= 0x2b47 && c <= 0x2b4c) || (c >= 0xfe64 && c <= 0xfe66) ||
         (c >= 0xff1c && c <= 0xff1e) || (c >= 0xffe9 && c <= 0xffec) ||
         // scalac also accepts Unicode category So (OTHER_SYMBOL) chars in
         // operator names — the Miscellaneous Symbols and Dingbats blocks
         // hold the ones real code uses (`'×/☃`, `a ★ b`). The range skips
         // 0x2768-0x2793, which are punctuation (Ps/Pe ornate parens) and
         // numbers (No dingbat digits), not So.
         (c >= 0x25a0 && c <= 0x25f7) ||
         (c >= 0x2600 && c <= 0x2767) || (c >= 0x2794 && c <= 0x27bf) ||
         (c >= 0x10d8e && c <= 0x10d8f) || (c >= 0x1f8d0 && c <= 0x1f8d8) ||
         (c >= 0x1eef0 && c <= 0x1eef1);
}

// SLS 6.12.3 gives an operator its precedence by its first character. An
// operator ending in `/` is never right-associative and never an assignment,
// so the left-associative class is the whole answer. The partition matches
// OP_TOKEN in grammar.js, whose first-character sets it has to agree with.
// `/` is absent because is_op_char rejects it, so no caller can pass one.
static enum TokenType op_left_class(int32_t first) {
  switch (first) {
    case '|': return OP_LEFT_OR;
    case '^': return OP_LEFT_XOR;
    case '&': return OP_LEFT_AND;
    case '=': case '!': return OP_LEFT_EQ;
    case '<': case '>': return OP_LEFT_REL;
    case ':': return OP_LEFT_COLON;
    case '+': case '-': return OP_LEFT_ADD;
    case '*': case '/': case '%': return OP_LEFT_MUL;
    default: return OP_LEFT_OTHER;
  }
}

// The right-associative twin of op_left_class: the precedence is still the
// first character's (SLS 6.12.3), the `:` ending only picks the side.
static enum TokenType op_right_class(int32_t first) {
  switch (first) {
    case '|': return OP_RIGHT_OR;
    case '^': return OP_RIGHT_XOR;
    case '&': return OP_RIGHT_AND;
    case '=': case '!': return OP_RIGHT_EQ;
    case '<': case '>': return OP_RIGHT_REL;
    case ':': return OP_RIGHT_COLON;
    case '+': case '-': return OP_RIGHT_ADD;
    case '*': case '/': case '%': return OP_RIGHT_MUL;
    default: return OP_RIGHT_OTHER;
  }
}

// The class of an operator a comment cut short, read from its last accepted
// character rather than its first: a `:` tail is right-associative, an `=`
// tail is an assignment (SLS 6.12.3 keeps `<=`, `>=`, `!=` and `=`-led
// spellings on the left side). `first`/`last`/`second` are the operator's
// first, last and second-to-last accepted characters.
static enum TokenType op_stopped_class(int32_t first, int32_t last,
                                       int32_t second, int32_t op_len) {
  if (last == ':') {
    return op_right_class(first);
  }
  // The `<=`/`>=`/`!=` carve-out is for the two-character spellings only:
  // `x /+!= y + z` assigns `y + z` to `x` (the run is longer than `!=`),
  // while `x != y` stays a comparison.
  bool comparison =
      (op_len == 2 && (second == '<' || second == '>' || second == '!')) ||
      first == '=';
  if (last == '=' && !comparison) {
    return OP_ASSIGN;
  }
  return op_left_class(first);
}

// Emits the operator's class token, or the generic name token where the
// class is not valid in this state.
static bool emit_op_class(TSLexer *lexer, const bool *valid_symbols,
                          enum TokenType cls) {
  if (valid_symbols[cls]) {
    lexer->result_symbol = cls;
    return true;
  }
  if (valid_symbols[OP_NAME]) {
    lexer->result_symbol = OP_NAME;
    return true;
  }
  return false;
}

// Mirrors the start class of XML_NAME in grammar.js. Every non-ASCII
// character is accepted, since the letter test is ASCII-only and the internal
// lexer rejects the name if it is not a letter after all.
static bool is_xml_name_start(int32_t c) {
  return is_alpha(c) || c == '_' || c > 127;
}

// An operator directly before one of these ends its expression, so no right
// operand can follow and the operator is postfix.
static bool is_close_or_separator(int32_t c) {
  return c == ')' || c == ']' || c == '}' || c == ',' || c == ';';
}

// We enumerate 3 types of strings that we need to handle differently:
// 1. Simple strings, `"..."` or `"""..."""`
// 2. Interpolated strings, `s"..."` or `f"..."` or `foo"..."` or foo"""...""".
// 3. Raw strings, `raw"..."`
typedef enum {
  STRING_MODE_SIMPLE,
  STRING_MODE_INTERPOLATED,
  STRING_MODE_RAW
} StringMode;

static bool scan_string_content(TSLexer *lexer, bool is_multiline, StringMode string_mode) {
  LOG("scan_string_content(%d, %d, %c)\n", is_multiline, string_mode, lexer->lookahead);
  unsigned closing_quote_count = 0;
  for (;;) {
    if (lexer->lookahead == '"') {
      advance(lexer);
      closing_quote_count++;
      if (!is_multiline) {
        lexer->result_symbol = SINGLE_LINE_STRING_END;
        lexer->mark_end(lexer);
        return true;
      }
      if (closing_quote_count >= 3 && lexer->lookahead != '"') {
        lexer->result_symbol = MULTILINE_STRING_END;
        lexer->mark_end(lexer);
        return true;
      }
    } else if (lexer->lookahead == '$' && string_mode != STRING_MODE_SIMPLE) {
      switch (string_mode) {
        case STRING_MODE_INTERPOLATED:
          lexer->result_symbol = is_multiline ? INTERPOLATED_MULTILINE_STRING_MIDDLE : INTERPOLATED_STRING_MIDDLE;
          break;
        case STRING_MODE_RAW:
          lexer->result_symbol = is_multiline ? RAW_STRING_MULTILINE_MIDDLE : RAW_STRING_MIDDLE;
          break;
        default:
          assert(false);          
      }
      lexer->mark_end(lexer);
      return true;
    } else {
      closing_quote_count = 0;
      if (lexer->lookahead == '\\') {
        // Multiline strings ignore escape sequences
        if (is_multiline || string_mode == STRING_MODE_RAW) {
          // FIXME: In raw string mode, we have to jump over escaped quotes.
          advance(lexer);
          // In single-line raw strings, `\"` is not translated to `"`, but it also does
          // not close the string. Likewise, `\\` is not translated to `\`, but it does
          // stop the second `\` from stopping a double-quote from closing the string.
          if (!is_multiline && string_mode == STRING_MODE_RAW && 
            (lexer->lookahead == '"' || lexer->lookahead == '\\')) {
            advance(lexer);
          }
        } else {
          lexer->result_symbol = string_mode == STRING_MODE_SIMPLE ? SIMPLE_STRING_MIDDLE : INTERPOLATED_STRING_MIDDLE;
          lexer->mark_end(lexer);
          return true;
        }
      // During error recovery and dynamic precedence resolution, the external 
      // scanner will be invoked with all valid_symbols set to true, which means
      // we will be asked to scan a string token when we are not actually in a 
      // string context. Here we detect these cases and return false.
      } else if (lexer->lookahead == '\n' && !is_multiline) {
        return false;
      } else if (lexer->eof(lexer)) {
        return false;
      } else {
        advance(lexer);
      }
    }
  }
}

// Consumes a block comment body, nesting per SLS 1.4. The caller has consumed
// the leading "/*". With stop_at_newline it stops at the first newline.
// Returns whether the comment closed on the line it started on. When
// saw_newline is given it reports whether the body crossed a line end —
// comments are transparent to scalac, so an embedded newline still ends the
// line the comment opened on.
static bool consume_block_comment_body_ex(TSLexer *lexer, bool stop_at_newline,
                                          bool *saw_newline) {
  unsigned depth = 1;
  while (depth > 0) {
    if (lexer->eof(lexer) || (stop_at_newline && lexer->lookahead == '\n')) {
      return false;
    }
    if (saw_newline && lexer->lookahead == '\n') {
      *saw_newline = true;
    }
    if (lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '*') {
        advance(lexer);
        depth++;
      }
    } else if (lexer->lookahead == '*') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        advance(lexer);
        depth--;
      }
    } else {
      advance(lexer);
    }
  }
  return true;
}

// Stops just past the matching "*/" (or at EOF).
static void consume_block_comment_body(TSLexer *lexer) {
  consume_block_comment_body_ex(lexer, false, NULL);
}

// Stops at a newline. Returns whether the comment ended on the line it
// started on. A comment crossing the line end means the line ends there.
static bool consume_block_comment_body_on_line(TSLexer *lexer) {
  return consume_block_comment_body_ex(lexer, true, NULL);
}

static bool finish_block_comment(TSLexer *lexer) {
  lexer->mark_end(lexer);
  lexer->result_symbol = BLOCK_COMMENT;
  LOG("    BLOCK_COMMENT\n");
  return true;
}

// The caller has consumed the leading "/*".
static bool lex_block_comment(TSLexer *lexer) {
  consume_block_comment_body(lexer);
  return finish_block_comment(lexer);
}

static bool scan_word(TSLexer *lexer, const char* const word) {
  for (uint8_t i = 0; word[i] != '\0'; i++) {
    if (lexer->lookahead != word[i]) {
      return false;
    }
    advance(lexer);
  }
  // `match_` must not match the keyword `match`.
  return !(is_alnum(lexer->lookahead) || lexer->lookahead == '_' ||
           lexer->lookahead == '$');
}

// Reads one identifier-like word into `buf`. Returns -1 when the word
// cannot be an ASCII keyword. The whole word is always consumed, so a
// failed keyword check never leaves the lexer mid-identifier.
// `underscore_tail`, when asked for, reports a final `_` that is not the
// whole word. The reference scanner reads a lone `_` as the wildcard.
static int read_word(TSLexer *lexer, char *buf, int cap,
                     bool *underscore_tail) {
  int len = 0;
  int count = 0;
  bool not_keyword = false;
  int32_t last = 0;
  while (is_alnum(lexer->lookahead) || lexer->lookahead == '_' ||
         lexer->lookahead == '$' || nonascii_id_start(lexer->lookahead)) {
    if (lexer->lookahead > 127 || len >= cap - 1) {
      not_keyword = true;
    } else {
      buf[len] = (char)lexer->lookahead;
      len++;
    }
    last = lexer->lookahead;
    count++;
    advance(lexer);
  }
  buf[len] = '\0';
  if (underscore_tail != NULL) {
    *underscore_tail = count > 1 && last == '_';
  }
  return not_keyword ? -1 : len;
}

static bool word_in(const char *word, const char *const words[],
                    unsigned count) {
  for (unsigned i = 0; i < count; i++) {
    if (strcmp(word, words[i]) == 0) {
      return true;
    }
  }
  return false;
}

// Whether a name follows the word just read, which is what makes an `end`
// tag a marker and an `open` a modifier. Block comments in between are
// transparent, as they are to the parser.
static void skip_blanks_and_block_comments(TSLexer *lexer) {
  for (;;) {
    advance_past_blanks(lexer);
    if (lexer->lookahead != '/') {
      return;
    }
    advance(lexer);
    if (lexer->lookahead != '*') {
      return;
    }
    advance(lexer);
    consume_block_comment_body(lexer);
  }
}

static bool name_follows_word(TSLexer *lexer) {
  skip_blanks_and_block_comments(lexer);
  return is_alpha(lexer->lookahead) || lexer->lookahead == '_' ||
         lexer->lookahead == '$' || lexer->lookahead == '`' ||
         lexer->lookahead > 127;
}

// The words that continue the expression before them instead of starting one.
// `if` is missing on purpose, since it does start one. A word longer than the
// buffer reads as -1, so grow the buffer along with the table.
static const char *const expression_tails[] = {
    "match", "catch", "finally", "else", "then",
    "do",    "yield", "while",   "with", "extends"};

static bool word_is_expression_tail_word(const char *word, int len) {
  // read_word returns -1 for a non-ASCII identifier, so `matché` never
  // reaches word_in as `match`. Math-symbol code points are not
  // identifier characters, so `match ≤ x` still reads as the keyword.
  return len > 0 && word_in(word, expression_tails,
                             sizeof(expression_tails) /
                                 sizeof(expression_tails[0]));
}

static bool word_is_expression_tail(TSLexer *lexer) {
  char word[sizeof "finally"];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  return word_is_expression_tail_word(word, len);
}

// No modifier precedes such a word, so `update match` stays a plain name. A
// definition keyword does follow one (`inline val`), which is why the two
// readers below keep their own names over the one table.
static bool modifier_word_allowed(TSLexer *lexer) {
  return !word_is_expression_tail(lexer);
}
// The right operand of an operator has to start an expression, so `??? match`
// on its own line is a statement rather than the tail of the line above.
static bool operand_word_allowed(TSLexer *lexer) {
  return !word_is_expression_tail(lexer);
}

static int32_t peek_past_blanks_comments(TSLexer *lexer);
static bool soft_keyword_starts_declaration(TSLexer *lexer);
static bool is_case_definition_word(TSLexer *lexer);
static void skip_group_char(TSLexer *lexer, int32_t *prev);

static bool skip_modifier_trivia(TSLexer *lexer) {
  int32_t c = peek_past_blanks_comments(lexer);
  while (c == '\n' || c == '\r') {
    advance(lexer);
    c = peek_past_blanks_comments(lexer);
  }
  return c != '/';
}

static bool modifier_name_follows(TSLexer *lexer) {
  return skip_modifier_trivia(lexer) && name_follows_word(lexer) &&
         modifier_word_allowed(lexer);
}

static const char *const definition_starts[] = {
    "def",  "val",    "var",    "type",  "given", "class",
    "object", "trait", "enum",   "final", "lazy", "override",
    "private", "protected", "sealed", "abstract", "implicit"};

static bool starts_definition(const char *word) {
  return word_in(word, definition_starts,
                 sizeof(definition_starts) / sizeof(definition_starts[0]));
}

static const struct {
  char first;
  const char *word;
  TSSymbol symbol;
} soft_modifiers[] = {
  {'e', "erased", ERASED_MODIFIER},
  {'o', "open", OPEN_MODIFIER},
  {'o', "opaque", OPAQUE_MODIFIER},
  {'i', "infix", INFIX_MODIFIER},
  {'t', "tracked", TRACKED_MODIFIER},
  {'t', "transparent", TRANSPARENT_MODIFIER},
  {'i', "inline", INLINE_MODIFIER},
  {'i', "into", INTO_MODIFIER},
  {'u', "update", UPDATE_MODIFIER},
  {'c', "consume", CONSUME_MODIFIER},
};

static const unsigned soft_modifier_count =
    sizeof(soft_modifiers) / sizeof(soft_modifiers[0]);

static bool skip_modifier_arguments(TSLexer *lexer) {
  while (lexer->lookahead == '(' || lexer->lookahead == '[') {
    int32_t open = lexer->lookahead;
    int32_t close = open == '(' ? ')' : ']';
    int32_t prev = open;
    unsigned depth = 1;
    advance(lexer);
    while (!lexer->eof(lexer) && depth > 0) {
      if (lexer->lookahead == open) {
        depth++;
      } else if (lexer->lookahead == close) {
        depth--;
      }
      skip_group_char(lexer, &prev);
    }
    if (depth != 0 || !skip_modifier_trivia(lexer)) {
      return false;
    }
  }
  return true;
}

static bool enum_body_follows(TSLexer *lexer) {
  advance(lexer);
  if (!skip_modifier_trivia(lexer)) {
    return true;
  }
  char word[sizeof "transparent"];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  if (len <= 0) {
    return true;
  }
  if (!skip_modifier_trivia(lexer) || lexer->lookahead != '=') {
    return true;
  }
  advance(lexer);
  if (lexer->lookahead != '>') {
    return true;
  }
  advance(lexer);
  if (!skip_modifier_trivia(lexer)) {
    return false;
  }
  len = read_word(lexer, word, (int)sizeof word, NULL);
  return len > 0 && (strcmp(word, "case") == 0 || starts_definition(word));
}

static bool enum_header_follows(TSLexer *lexer) {
  if (!skip_modifier_trivia(lexer)) {
    return false;
  }
  if (lexer->lookahead == '`') {
    advance(lexer);
    while (lexer->lookahead != '`') {
      if (lexer->eof(lexer) || lexer->lookahead == '\n' || lexer->lookahead == '\r') {
        return false;
      }
      advance(lexer);
    }
    advance(lexer);
  } else if (is_op_char(lexer->lookahead)) {
    while (is_op_char(lexer->lookahead)) {
      advance(lexer);
    }
  } else {
    char name[sizeof "finally"];
    int len = read_word(lexer, name, (int)sizeof name, NULL);
    if (len == 0 || word_is_expression_tail_word(name, len)) {
      return false;
    }
  }
  if (!skip_modifier_trivia(lexer) || !skip_modifier_arguments(lexer)) {
    return false;
  }
  switch (lexer->lookahead) {
  case '{':
    return enum_body_follows(lexer);
  case ':':
  case '@':
    return true;
  default:
    break;
  }
  static const char *const suffixes[] = {
      "extends", "derives", "uses", "private", "protected"};
  char word[sizeof "protected"];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  return len > 0 && word_in(word, suffixes, sizeof(suffixes) / sizeof(suffixes[0]));
}

static bool declaration_modifier_follows(TSLexer *lexer, TSSymbol modifier) {
  char word[sizeof "transparent"];
  for (;;) {
    if (!skip_modifier_trivia(lexer)) {
      return false;
    }
    int len = read_word(lexer, word, (int)sizeof word, NULL);
    if (len == 0) {
      return false;
    }
    if (len > 0 && strcmp(word, "case") == 0) {
      return is_case_definition_word(lexer);
    }
    if (len > 0 && strcmp(word, "enum") == 0) {
      return enum_header_follows(lexer);
    }
    if (len > 0 && strcmp(word, "given") == 0) {
      int32_t c = peek_past_blanks_comments(lexer);
      if (c == '(' || c == '[') {
        if (!skip_modifier_arguments(lexer)) {
          return false;
        }
        c = lexer->lookahead;
        return c == '=' || c == ':' ||
               soft_keyword_starts_declaration(lexer);
      }
      return (c >= '0' && c <= '9') ||
             (c != '/' && c != '=' && soft_keyword_starts_declaration(lexer));
    }
    if (len > 0 && starts_definition(word)) {
      return true;
    }
    if (modifier == ERASED_MODIFIER || modifier == CONSUME_MODIFIER ||
        modifier == TRACKED_MODIFIER) {
      skip_blanks_and_block_comments(lexer);
      if (lexer->lookahead == ':') {
        return true;
      }
    }
    unsigned i = 0;
    while (i < soft_modifier_count &&
           (len < 0 || strcmp(soft_modifiers[i].word, word) != 0)) {
      i++;
    }
    if (i == soft_modifier_count) {
      return false;
    }
  }
}

// `inline` also prefixes the scrutinee of `inline 1 match`, and it can end a
// modifier line whose definition is on the next one.
static bool inline_modifier_follows(TSLexer *lexer) {
  if (peek_past_blanks_comments(lexer) == '/') {
    return false;
  }
  if (name_follows_word(lexer)) {
    return modifier_word_allowed(lexer);
  }
  // A scrutinee starts an expression. See canStartExprTokens in the
  // reference parser.
  if ((lexer->lookahead >= '0' && lexer->lookahead <= '9') ||
      lexer->lookahead == '"' || lexer->lookahead == '\'' ||
      lexer->lookahead == '(' || lexer->lookahead == '{' ||
      lexer->lookahead == '-') {
    return true;
  }
  if (lexer->lookahead != '\n' && lexer->lookahead != '\r') {
    return false;
  }
  while (is_space(lexer->lookahead)) {
    advance(lexer);
  }
  // Across a line break only a reserved word counts. A soft modifier there
  // would be a name too, and `val b = inline` followed by such a line is a
  // value rather than a modifier list.
  char word[sizeof "transparent"];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  return len > 0 && starts_definition(word);
}

// True when `class` or `object` follows `case`, marking a definition not a
// clause. Reads the whole word so an identifier like `cobject` is not misread
// as `c` plus `object` by chained scan_word calls. Advances the lexer.
static bool is_case_definition_word(TSLexer *lexer) {
  if (peek_past_blanks_comments(lexer) == '/') {
    return false;
  }
  char word[sizeof "object"];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  return len > 0 &&
         (strcmp(word, "class") == 0 || strcmp(word, "object") == 0);
}

// True when the line starts a `case` clause and not a `case class`/`case
// object` definition. Advances the lexer. The caller must have called
// mark_end already, or must return false.
static bool is_case_clause_intro(TSLexer *lexer) {
  return scan_word(lexer, "case") && !is_case_definition_word(lexer);
}

// Result of looking for a comment at a layout boundary (INDENT/OUTDENT).
typedef enum {
  COMMENT_NONE,   // not a comment; the lexer may have advanced past a lone '/'
  COMMENT_LEXED,  // a block comment was lexed as BLOCK_COMMENT: return true
  COMMENT_ABORT,  // a comment starts here: give up on the layout token
  COMMENT_SAME_LINE_CODE,  // comments skipped, code follows on the same
                           // line and its column is the indentation
} CommentAtLayout;

// Comments must not affect indentation. Block comments have to be lexed
// here because the internal lexer no longer knows them.
static CommentAtLayout check_comment_at_layout(TSLexer *lexer,
                                               const bool *valid_symbols) {
  if (lexer->lookahead != '/') {
    return COMMENT_NONE;
  }
  advance(lexer);
  if (lexer->lookahead == '*' && valid_symbols[BLOCK_COMMENT]) {
    advance(lexer);
    for (;;) {
      consume_block_comment_body(lexer);
      advance_past_blanks(lexer);
      if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
          lexer->lookahead == '\r') {
        finish_block_comment(lexer);
        return COMMENT_LEXED;
      }
      if (lexer->lookahead == '/') {
        advance(lexer);
        if (lexer->lookahead == '*') {
          advance(lexer);
          continue;  // another block comment on the same line
        }
        if (lexer->lookahead == '/') {
          // The extent cannot be re-marked back, so consume the trailing
          // line comment into the comment token.
          while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
            advance(lexer);
          }
          finish_block_comment(lexer);
          return COMMENT_LEXED;
        }
        // A lone '/' is code. The off-by-one column is harmless.
        return COMMENT_SAME_LINE_CODE;
      }
      return COMMENT_SAME_LINE_CODE;
    }
  }
  if (lexer->lookahead == '/' || lexer->lookahead == '*') {
    return COMMENT_ABORT;
  }
  // A lone '/' is not a comment. The lexer stays advanced past it.
  return COMMENT_NONE;
}

// With the lexer just past the `/` that opens a comment (COMMENT_ABORT), skips
// that comment and any comments and blank space after it. Returns the column
// of the code that follows, or -1 at the end of the input.
static int16_t code_column_past_comments(TSLexer *lexer) {
  for (;;) {
    if (lexer->lookahead == '*') {
      advance(lexer);
      consume_block_comment_body(lexer);
    } else {
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
    }
    while (!lexer->eof(lexer) && is_space(lexer->lookahead)) {
      advance(lexer);
    }
    if (lexer->eof(lexer)) {
      return -1;
    }
    int16_t column = (int16_t)lexer->get_column(lexer);
    if (lexer->lookahead != '/') {
      return column;
    }
    advance(lexer);
    if (lexer->lookahead != '/' && lexer->lookahead != '*') {
      return column;  // a lone '/' is code
    }
  }
}

// Skips a delimited body (a string or a back-ticked identifier) whose opening
// delimiter the caller has consumed. Stops after the closing `close` or at
// EOL/EOF. With escapes, a backslash escapes the next character.
static void skip_delimited(TSLexer *lexer, int32_t close, bool escapes) {
  while (!lexer->eof(lexer) && lexer->lookahead != close &&
         lexer->lookahead != '\n') {
    if (escapes && lexer->lookahead == '\\') {
      advance(lexer);
    }
    advance(lexer);
  }
  if (lexer->lookahead == close) {
    advance(lexer);
  }
}

// After an opening `'`. A character literal reveals no code and returns 0. A
// quote reveals its first character, which the caller still needs for bracket
// depth, so that character is returned instead.
static int32_t skip_char_or_quote_tail(TSLexer *lexer) {
  if (lexer->lookahead == '\\') {
    advance(lexer);
    if (!lexer->eof(lexer) && lexer->lookahead != '\n') {
      advance(lexer);
    }
    if (lexer->lookahead == '\'') {
      advance(lexer);
    }
    return 0;
  }
  if (lexer->eof(lexer) || lexer->lookahead == '\n') {
    return 0;
  }
  int32_t quoted = lexer->lookahead;
  advance(lexer);
  if (lexer->lookahead == '\'') {
    advance(lexer);  // a character literal: `quoted` was not code
    return 0;
  }
  return quoted;
}

// Skips a triple-quoted string's body after its opening `"""`, stopping
// just past the closing quote run or at EOF. scan_string_content accepts a
// run of any length, so only a non-quote after at least three quotes ends
// the string; a fourth quote must not reopen a string and hide the `)`
// that closes the group.
static void skip_multiline_string_body(TSLexer *lexer) {
  unsigned quote_count = 0;
  while (!lexer->eof(lexer)) {
    if (lexer->lookahead == '"') {
      advance(lexer);
      quote_count++;
      if (quote_count >= 3 && lexer->lookahead != '"') {
        return;
      }
    } else {
      quote_count = 0;
      advance(lexer);
    }
  }
}

// Identifier-continue characters: an interpolator is any identifier
// immediately followed by a quote (`s"..."`, `raw"..."`, custom names).
static bool is_id_continue(int32_t c) {
  return is_alnum(c) || c == '_' || c == '$' || nonascii_id_start(c);
}

// A `"` right after an identifier character opens an interpolated string;
// the identifier itself was already consumed as ordinary group text.
static bool is_interpolated_string_start(int32_t prev) {
  return is_id_continue(prev) && !(prev >= '0' && prev <= '9');
}

// Skips an interpolated string body after its opening quote(s). `$ident`
// and `$` before a non-`{` character cannot hold delimiters; `${` opens a
// brace-balanced block scanned as ordinary group text, so a `)` or `"`
// inside an interpolation never ends the string early.
static void skip_interpolated_string(TSLexer *lexer, bool escapes,
                                     int32_t *prev_out) {
  while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
    if (lexer->lookahead == '"') {
      advance(lexer);
      *prev_out = '"';
      return;
    }
    if (lexer->lookahead == '\\' && escapes) {
      advance(lexer);
      if (!lexer->eof(lexer)) {
        advance(lexer);
      }
      continue;
    }
    if (lexer->lookahead == '$') {
      advance(lexer);
      if (lexer->lookahead == '{') {
        advance(lexer);
        int brace_depth = 1;
        while (!lexer->eof(lexer) && brace_depth > 0) {
          if (lexer->lookahead == '{') {
            brace_depth++;
            advance(lexer);
          } else if (lexer->lookahead == '}') {
            brace_depth--;
            advance(lexer);
          } else {
            skip_group_char(lexer, prev_out);
          }
        }
      }
      continue;
    }
    advance(lexer);
  }
}

// The triple-quoted variant: the body may span lines and ends at a run of
// three or more quotes, matching skip_multiline_string_body.
static void skip_interpolated_multiline(TSLexer *lexer, int32_t *prev_out) {
  unsigned quote_count = 0;
  while (!lexer->eof(lexer)) {
    if (lexer->lookahead == '"') {
      advance(lexer);
      quote_count++;
      if (quote_count >= 3 && lexer->lookahead != '"') {
        *prev_out = '"';
        return;
      }
      continue;
    }
    quote_count = 0;
    if (lexer->lookahead == '$') {
      advance(lexer);
      if (lexer->lookahead == '{') {
        advance(lexer);
        int brace_depth = 1;
        while (!lexer->eof(lexer) && brace_depth > 0) {
          if (lexer->lookahead == '{') {
            brace_depth++;
            advance(lexer);
          } else if (lexer->lookahead == '}') {
            brace_depth--;
            advance(lexer);
          } else {
            skip_group_char(lexer, prev_out);
          }
        }
      }
      continue;
    }
    advance(lexer);
  }
  *prev_out = '"';
}

// Skips the non-delimiter character under the lookahead inside a balanced
// group, honoring strings (including triple-quoted and interpolated ones),
// character and symbol literals, backquoted identifiers, and both comment
// forms, so a `(`, `)`, `[` or `]` inside them never changes the depth.
// `prev` tracks the last consumed character so a quote right after an
// identifier is read as an interpolated string. Other characters are
// consumed by one.
static void skip_group_char(TSLexer *lexer, int32_t *prev) {
  int32_t c = lexer->lookahead;
  if (c == '"') {
    advance(lexer);
    if (lexer->lookahead == '"') {
      advance(lexer);
      if (lexer->lookahead == '"') {
        advance(lexer);
        if (is_interpolated_string_start(*prev)) {
          skip_interpolated_multiline(lexer, prev);
        } else {
          skip_multiline_string_body(lexer);
          *prev = '"';
        }
      } else {
        // `""` is the empty string; the second quote was the closer.
        *prev = '"';
      }
      return;
    }
    if (is_interpolated_string_start(*prev)) {
      skip_interpolated_string(lexer, true, prev);
    } else {
      skip_delimited(lexer, '"', true);
      *prev = '"';
    }
    return;
  }
  if (c == '\'') {
    advance(lexer);
    // A character literal is consumed; a symbol literal's head is word
    // characters only, so the caller's loop finishes it harmlessly.
    skip_char_or_quote_tail(lexer);
    *prev = c;
    return;
  }
  if (c == '`') {
    advance(lexer);
    skip_delimited(lexer, '`', false);
    *prev = '`';
    return;
  }
  if (c == '/') {
    advance(lexer);
    if (lexer->lookahead == '/') {
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      *prev = '/';
      return;
    }
    if (lexer->lookahead == '*') {
      advance(lexer);
      consume_block_comment_body(lexer);
      *prev = '/';
      return;
    }
    *prev = '/';
    return;
  }
  advance(lexer);
  *prev = c;
}

// Whether the rest of the line holds only blanks and comments. A comment
// running past the line end still counts as blank because comments are
// transparent to scalac, but code after a closed block comment does not.
static bool rest_of_line_is_blank_or_comments(TSLexer *lexer) {
  for (;;) {
    advance_past_blanks(lexer);
    if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
        lexer->lookahead == '\r') {
      return true;
    }
    if (lexer->lookahead != '/') {
      return false;
    }
    advance(lexer);
    if (lexer->lookahead == '/') {
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      return true;
    }
    if (lexer->lookahead != '*') {
      return false;  // a lone '/' is code
    }
    advance(lexer);
    consume_block_comment_body_ex(lexer, false, NULL);
  }
}

// scalac's followingIsLambdaAfterColon. A type parameter clause is left out,
// since colon_argument does not take one.
static bool colon_lambda_follows(TSLexer *lexer, int16_t region_width) {
  if (lexer->lookahead == '(') {
    int depth = 0;
    do {
      if (lexer->lookahead == '(') {
        depth++;
      } else if (lexer->lookahead == ')') {
        depth--;
      }
      advance(lexer);
    } while (depth > 0 && !lexer->eof(lexer));
  } else if (is_alpha(lexer->lookahead) || lexer->lookahead == '_' ||
             lexer->lookahead == '$') {
    char word[2];
    read_word(lexer, word, (int)sizeof word, NULL);
  } else {
    return false;
  }
  advance_past_blanks(lexer);
  if (lexer->lookahead == '?') {
    advance(lexer);
  }
  if (lexer->lookahead == 0x21D2) {
    advance(lexer);
  } else {
    if (lexer->lookahead != '=') {
      return false;
    }
    advance(lexer);
    if (lexer->lookahead != '>') {
      return false;
    }
    advance(lexer);
  }
  if (is_op_char(lexer->lookahead) ||
      !rest_of_line_is_blank_or_comments(lexer)) {
    return false;
  }
  for (;;) {
    if (lexer->eof(lexer)) {
      return true;
    }
    if (lexer->lookahead == '\r') {
      advance(lexer);
    }
    if (lexer->lookahead != '\n') {
      return false;
    }
    advance(lexer);
    int16_t width = 0;
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      advance(lexer);
      width++;
    }
    if (!lexer->eof(lexer) && lexer->lookahead != '\n' &&
        lexer->lookahead != '\r') {
      return width > region_width;
    }
  }
}

// Whether a lone `:` opens an empty body closed by an end marker: the rest
// of its line is blank (the caller checked) and the next significant line
// starts with `end` plus a name. Mirrors the trivial-end rule that fires
// when that word is scanned. Advances the lexer; the caller must have
// marked the token end already, or must return false.
static bool empty_body_end_follows(TSLexer *lexer) {
  for (;;) {
    while (!lexer->eof(lexer) && (lexer->lookahead == ' ' ||
                                   lexer->lookahead == '\t' ||
                                   lexer->lookahead == '\n' ||
                                   lexer->lookahead == '\r')) {
      advance(lexer);
    }
    if (lexer->eof(lexer)) {
      return false;
    }
    if (lexer->lookahead != '/') {
      break;
    }
    advance(lexer);
    if (lexer->lookahead == '/') {
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      continue;
    }
    if (lexer->lookahead != '*') {
      return false;  // a lone '/' is code
    }
    advance(lexer);
    consume_block_comment_body(lexer);
  }
  char word[16];
  int len = read_word(lexer, word, (int)sizeof word, NULL);
  return len == 3 && strcmp(word, "end") == 0 && name_follows_word(lexer);
}
// Whether a real operand follows the operator. Comments and a single line
// break are transparent, so scalac reads the next real token across them.
// A blank line (two line breaks) is a statement separator — unless it sits
// inside brackets, where scalac disables newline separation. The scanner
// keeps no bracket depth across tokens, so a blank triggers a lookahead
// walk instead: an unmatched closing bracket ahead proves nesting (the
// search continues past the blank), while end of input or `;` proves
// statement level (the search ends). A line holding only a comment is not
// blank — a comment is content to scalac — so it resets the break count
// instead of ending the search. A comment-only tail to EOF, a closing
// delimiter and a list separator are all no operand. A CRLF pair counts
// as one line break.
//
// The nesting walk consumes past the operand, so the caller must not
// re-read the lexer afterwards: it sets `nested_ready`, and the callers
// consume the stashed verdict instead of examining the new position.
static bool blank_nested_operand(TSLexer *lexer, Scanner *scanner);

static bool has_operand(TSLexer *lexer, Scanner *scanner) {
  scanner->nested_ready = 0;
  int line_breaks = 0;
  for (;;) {
    if (lexer->eof(lexer)) {
      return false;
    }
    int32_t c = lexer->lookahead;
    if (c == '\n') {
      if (++line_breaks >= 2) {
        // Inside brackets the blank is transparent: keep the search
        // alive. Otherwise it separates statements and ends it.
        bool operand_ok = blank_nested_operand(lexer, scanner);
        return scanner->nested_ready && operand_ok;
      }
      advance(lexer);
      continue;
    }
    if (c == '\r') {
      advance(lexer);
      if (lexer->lookahead == '\n') {
        advance(lexer);
      }
      if (++line_breaks >= 2) {
        bool operand_ok = blank_nested_operand(lexer, scanner);
        return scanner->nested_ready && operand_ok;
      }
      continue;
    }
    if (is_space(c)) {
      advance(lexer);
      continue;
    }
    if (c != '/') {
      return !is_close_or_separator(c);
    }
    advance(lexer);
    if (lexer->lookahead == '/') {
      // A line comment makes its line non-blank: the break that ends it
      // starts a fresh count instead of ending the search.
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      line_breaks = 0;
      continue;
    }
    if (lexer->lookahead != '*') {
      return true;  // a lone '/' is code
    }
    advance(lexer);
    consume_block_comment_body(lexer);
    // A block comment is content too, so a break past it keeps the search
    // alive the same way a break past a line comment does.
    line_breaks = 0;
  }
}

// Skips blanks and comments for the `enum`/`given` definition peeks. Returns
// the character the peek should inspect — the real lookahead, or '/' when a
// lone slash (an operator, not a comment) was consumed. The caller may only
// return a verdict after this: the position is already past what was read,
// which is fine because `return false` rewinds and `return true` extends the
// token only up to the last mark_end.
static int32_t peek_past_blanks_comments(TSLexer *lexer) {
  for (;;) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      advance(lexer);
    }
    if (lexer->lookahead != '/') {
      return lexer->lookahead;
    }
    advance(lexer);
    if (lexer->lookahead == '/') {
      // A line comment runs to the newline; the declaration prefix never
      // crosses it, so the peek stops there too.
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      return lexer->lookahead;
    }
    if (lexer->lookahead == '*') {
      advance(lexer);
      consume_block_comment_body(lexer);
      continue;
    }
    return '/';
  }
}

// Whether the soft keyword just read (`export`) opens a declaration rather
// than serving as an operand. Scala 2 reads `export` as an ordinary
// identifier (`10 / export` is division), so the continuation decides: an
// identifier start — ASCII, `_`, `$`, a back-quoted name, or a non-ASCII
// letter — opens a path, and a standalone `=` assigns the variable. Both
// block and line comments are transparent to the parser, so they are skipped
// here too; a line comment ends the declaration prefix, so it reads as "no
// continuation" (an operand). Anything else — call parentheses, a member's
// `.`, an operator, the line end — leaves the word an operand. An
// expression tail (`match`, `case`, …) continues the operand instead:
// `10 / export match {…}` divides before matching. This mirrors
// the parser's export declaration, which accepts comments before its path.
static bool soft_keyword_starts_declaration(TSLexer *lexer) {
  for (;;) {
    advance_past_blanks(lexer);
    if (lexer->lookahead != '/') {
      break;
    }
    advance(lexer);
    if (lexer->lookahead == '/') {
      while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
        advance(lexer);
      }
      return false;
    }
    if (lexer->lookahead != '*') {
      return false;  // a lone '/' is an operator, not a comment
    }
    advance(lexer);
    consume_block_comment_body(lexer);
  }
  int32_t c = lexer->lookahead;
  if (is_alpha(c) || c == '_' || c == '$' || c == '`' ||
      nonascii_id_start(c)) {
    // A tail keyword is the operand's continuation, not a path start.
    // Back-quoted and non-ASCII names are always paths: the tail check
    // reads a plain word, so it is only consulted for one.
    if (is_alpha(c) && word_is_expression_tail(lexer)) {
      return false;
    }
    return true;
  }
  if (c == '=') {
    advance(lexer);
    return !is_op_char(lexer->lookahead);
  }
  return false;
}

// True when the identifier under the lookahead is an interpolator: a name
// immediately followed by a quote (`s"..."`). `given s"..."` calls `given`
// with an interpolated string, so the name is an operand, not the given's
// declared name.
static bool name_is_interpolator(TSLexer *lexer) {
  char word[sizeof "finally"];
  if (read_word(lexer, word, (int)sizeof word, NULL) <= 0) {
    return false;
  }
  return peek_past_blanks_comments(lexer) == '"';
}

// Reads the run of opchars at the lookahead into `op`. Only the first 3 are
// kept, since a longer run is never a symbolic keyword. Returns the full
// length and advances the lexer past the run.
static int read_op_chars(TSLexer *lexer, char op[4]) {
  int len = 0;
  while (is_op_char(lexer->lookahead)) {
    if (len < 3) {
      op[len] = (char)lexer->lookahead;
    }
    len++;
    advance(lexer);
  }
  op[len < 3 ? len : 3] = '\0';
  return len;
}

// The keywords made of opchars, `<%` aside, which is Scala 2 only. Each lexes
// as its own token and never as an identifier, so the leading infix test,
// which asks for an identifier, always rejects one.
// See: https://docs.scala-lang.org/scala3/reference/syntax.html#regular-keywords
static bool is_symbolic_keyword(const char *op, int len) {
  switch (len) {
    case 1:
      return op[0] == '=' || op[0] == ':' || op[0] == '#' || op[0] == '@';
    case 2:
      return (op[0] == '=' && op[1] == '>') ||
             (op[0] == '<' && (op[1] == '-' || op[1] == ':' || op[1] == '%')) ||
             (op[0] == '>' && op[1] == ':');
    case 3:
      return (op[0] == '?' && op[1] == '=' && op[2] == '>') ||
             (op[0] == '=' && op[1] == '>' && op[2] == '>');
    default:
      return false;
  }
}

// The operator names that can start an expression. Every other one is binary,
// so it leaves no operand for the operator ahead of it. See isUnary in the
// reference compiler.
static bool is_unary_op(const char *op, int len) {
  return len == 1 &&
         (op[0] == '-' || op[0] == '+' || op[0] == '~' || op[0] == '!');
}

// Words that open a definition and never start an expression. After a blank
// line they prove a new statement at block level, so the nesting walk below
// ends the search on them instead of walking the rest of the block. A brace
// block is an operand, so the check only runs at the walk's own block
// level; `given`, `export` and `enum` stay out because they also read as
// plain identifiers.
static const char *const statement_words[] = {
    "abstract", "case",     "class",   "def",   "final", "implicit",
    "import",   "lazy",     "object",  "override", "package", "private",
    "protected", "sealed",  "trait",   "type",  "val",   "var"};

// XML name-continue characters, mirroring XML_NAME in grammar.js
// (`[_\p{L}][-.:_\p{L}\p{Nd}]*`): ASCII letters and digits plus `_`,
// `-`, `.`, `:` and non-ASCII identifier starts.
static bool is_xml_name_continue(int32_t c) {
  return is_alnum(c) || c == '_' || c == '-' || c == '.' || c == ':' ||
         nonascii_id_start(c);
}

// Whether the character before a `<` in the blank-line walk ends an
// operand, which rules out an XML literal: after an operand `<` is the
// less-than operator (`f(a<b)`), while an XML literal only opens where
// an operand can start.
static bool walk_lt_ends_operand(int32_t prev) {
  return is_id_continue(prev) || prev == ')' || prev == ']' ||
         prev == '}' || prev == '"' || prev == '\'' || prev == '`' ||
         prev == '.';
}

// Skips a `{...}` block embedded in XML markup or content (attribute
// values and element holes hold ordinary Scala). Only the braces nest:
// strings, comments and character literals ride through
// `skip_group_char`, so a brace inside them never changes the depth and
// every delimiter inside the block stays balanced there.
static void skip_xml_hole(TSLexer *lexer, int32_t *prev) {
  int depth = 1;
  advance(lexer);
  *prev = '{';
  while (!lexer->eof(lexer) && depth > 0) {
    if (lexer->lookahead == '{') {
      depth++;
      advance(lexer);
      *prev = '{';
    } else if (lexer->lookahead == '}') {
      depth--;
      advance(lexer);
      *prev = '}';
    } else {
      skip_group_char(lexer, prev);
    }
  }
}

// Reads an XML open-tag head after `<name` (the name is already
// consumed): attributes with quoted or `{...}` values, through the
// closing `>`. Returns 1 for `>` (content follows), 0 for `/>`
// (self-closed) and -1 when the head is not well-formed XML. Either way
// the lexer sits past what was consumed, which is safe to resume the
// walk from: names, blanks, `=` and quoted values never change the
// bracket depth, and a `{...}` hole stays balanced.
static int skip_xml_tag_head(TSLexer *lexer, int32_t *prev) {
  for (;;) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' ||
           lexer->lookahead == '\n' || lexer->lookahead == '\r') {
      advance(lexer);
    }
    *prev = ' ';
    if (lexer->eof(lexer)) {
      return -1;
    }
    int32_t c = lexer->lookahead;
    if (c == '>') {
      advance(lexer);
      *prev = '>';
      return 1;
    }
    if (c == '/') {
      advance(lexer);
      if (lexer->lookahead == '>') {
        advance(lexer);
        *prev = '>';
        return 0;
      }
      *prev = '/';
      return -1;
    }
    if (!is_xml_name_start(c)) {
      return -1;
    }
    while (is_xml_name_continue(lexer->lookahead)) {
      advance(lexer);
    }
    *prev = 'a';
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' ||
           lexer->lookahead == '\n' || lexer->lookahead == '\r') {
      advance(lexer);
    }
    if (lexer->lookahead != '=') {
      continue;
    }
    advance(lexer);
    *prev = '=';
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' ||
           lexer->lookahead == '\n' || lexer->lookahead == '\r') {
      advance(lexer);
    }
    int32_t q = lexer->lookahead;
    if (q == '"' || q == '\'') {
      advance(lexer);
      while (!lexer->eof(lexer) && lexer->lookahead != q) {
        advance(lexer);
      }
      if (!lexer->eof(lexer)) {
        advance(lexer);
      }
      *prev = q;
    } else if (q == '{') {
      skip_xml_hole(lexer, prev);
    } else {
      return -1;
    }
  }
}

// Skips an XML literal whose `<` is already consumed and whose lookahead
// starts the element name, so the blank-line walk never mistakes content
// for Scala delimiters: a `)` in element text (`<x>)</x>`) proves no
// nesting, and delimiters inside `{...}` holes or quoted attribute values
// stay balanced there. Stops past the matching end tag; on malformed
// markup it simply stops early and the walk resumes, which matches the
// old behavior for the span consumed so far. Element text follows
// grammar.js `xml_text` (no bare `<`, `{` or `}`): `<` opens markup, a
// `{` hole or an `&` entity, and anything else is literal content.
static void skip_xml_literal(TSLexer *lexer, int32_t *prev) {
  while (is_xml_name_continue(lexer->lookahead)) {
    advance(lexer);
  }
  *prev = 'a';
  if (skip_xml_tag_head(lexer, prev) != 1) {
    return;
  }
  int elem_depth = 1;
  for (;;) {
    if (lexer->eof(lexer)) {
      *prev = ' ';
      return;
    }
    int32_t c = lexer->lookahead;
    if (c == '{') {
      skip_xml_hole(lexer, prev);
      continue;
    }
    if (c == '&') {
      advance(lexer);
      while (!lexer->eof(lexer) && lexer->lookahead != ';' &&
             lexer->lookahead != '<') {
        advance(lexer);
      }
      if (!lexer->eof(lexer) && lexer->lookahead == ';') {
        advance(lexer);
        *prev = ';';
      } else {
        *prev = '&';
      }
      continue;
    }
    if (c != '<') {
      advance(lexer);
      *prev = c;
      continue;
    }
    advance(lexer);
    int32_t n = lexer->lookahead;
    if (n == '/') {
      advance(lexer);
      while (is_xml_name_continue(lexer->lookahead)) {
        advance(lexer);
      }
      while (lexer->lookahead == ' ' || lexer->lookahead == '\t' ||
             lexer->lookahead == '\n' || lexer->lookahead == '\r') {
        advance(lexer);
      }
      if (lexer->lookahead == '>') {
        advance(lexer);
      }
      *prev = '>';
      if (--elem_depth == 0) {
        return;
      }
      continue;
    }
    if (n == '?') {
      advance(lexer);
      bool saw_q = false;
      while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '?') {
          saw_q = true;
          advance(lexer);
        } else if (lexer->lookahead == '>' && saw_q) {
          advance(lexer);
          break;
        } else {
          saw_q = false;
          advance(lexer);
        }
      }
      *prev = '>';
      continue;
    }
    if (n == '!') {
      advance(lexer);
      if (lexer->lookahead == '-') {
        advance(lexer);
        if (lexer->lookahead == '-') {
          advance(lexer);
          int dashes = 0;
          while (!lexer->eof(lexer)) {
            if (lexer->lookahead == '-') {
              dashes++;
              advance(lexer);
            } else if (lexer->lookahead == '>' && dashes >= 2) {
              advance(lexer);
              break;
            } else {
              dashes = 0;
              advance(lexer);
            }
          }
          *prev = '>';
          continue;
        }
        *prev = '-';
        continue;
      }
      if (lexer->lookahead == '[') {
        static const char cdata[] = "CDATA[";
        advance(lexer);
        int i = 0;
        while (i < 6 && lexer->lookahead == cdata[i]) {
          advance(lexer);
          i++;
        }
        if (i == 6) {
          int brackets = 0;
          while (!lexer->eof(lexer)) {
            if (lexer->lookahead == ']') {
              brackets++;
              advance(lexer);
            } else if (lexer->lookahead == '>' && brackets >= 2) {
              advance(lexer);
              break;
            } else {
              brackets = 0;
              advance(lexer);
            }
          }
          *prev = '>';
          continue;
        }
        *prev = '[';
        continue;
      }
      *prev = '!';
      continue;
    }
    if (is_xml_name_start(n)) {
      while (is_xml_name_continue(lexer->lookahead)) {
        advance(lexer);
      }
      *prev = 'a';
      int head = skip_xml_tag_head(lexer, prev);
      if (head == 1) {
        elem_depth++;
      } else if (head == -1) {
        return;
      }
      continue;
    }
    continue;
  }
}

// Skips a standalone XML comment, CDATA section, or processing
// instruction whose `<` is already consumed, so the blank-line walk never
// mistakes their text for Scala delimiters: a `)` in `<!-- ) -->` proves
// no nesting, exactly like one in `<x>)</x>`. Grammar.js `_xml_node`
// accepts each outside any element. On markup that is none of the three
// the lexer sits past the consumed opener and the walk resumes there,
// like `skip_xml_literal` on a malformed head; in valid code an immediate
// `<!` or `<?` where an operand can start is always such markup.
static void skip_xml_standalone(TSLexer *lexer, int32_t *prev) {
  if (lexer->lookahead == '?') {
    advance(lexer);
    bool saw_q = false;
    while (!lexer->eof(lexer)) {
      if (lexer->lookahead == '?') {
        saw_q = true;
        advance(lexer);
      } else if (lexer->lookahead == '>' && saw_q) {
        advance(lexer);
        break;
      } else {
        saw_q = false;
        advance(lexer);
      }
    }
    *prev = '>';
    return;
  }
  if (lexer->lookahead != '!') {
    return;
  }
  advance(lexer);
  if (lexer->lookahead == '-') {
    advance(lexer);
    if (lexer->lookahead != '-') {
      *prev = '-';
      return;
    }
    advance(lexer);
    int dashes = 0;
    while (!lexer->eof(lexer)) {
      if (lexer->lookahead == '-') {
        dashes++;
        advance(lexer);
      } else if (lexer->lookahead == '>' && dashes >= 2) {
        advance(lexer);
        break;
      } else {
        dashes = 0;
        advance(lexer);
      }
    }
    *prev = '>';
    return;
  }
  if (lexer->lookahead == '[') {
    static const char cdata[] = "CDATA[";
    advance(lexer);
    int i = 0;
    while (i < 6 && lexer->lookahead == cdata[i]) {
      advance(lexer);
      i++;
    }
    if (i == 6) {
      int brackets = 0;
      while (!lexer->eof(lexer)) {
        if (lexer->lookahead == ']') {
          brackets++;
          advance(lexer);
        } else if (lexer->lookahead == '>' && brackets >= 2) {
          advance(lexer);
          break;
        } else {
          brackets = 0;
          advance(lexer);
        }
      }
      *prev = '>';
      return;
    }
    *prev = '[';
    return;
  }
  *prev = '!';
}

// Whether a blank line inside the operand search sits inside brackets.
// The scanner keeps no bracket depth across tokens, so the walk looks
// ahead instead, tracking parenthesis and brace depth over subsequent
// lines while skipping whitespace, comments, strings (with interpolation
// holes), character literals and XML literals (whose text can hold any
// delimiter). The first unmatched closing parenthesis
// or bracket proves nesting: balanced code cannot close what it never
// opened, unless the post-blank line sits at the statement's own level
// inside the active indentation region while the closer sits below that
// region. Then the region closed first and the blank separated its
// statements: an indented block holds statements even as a call argument.
// A deeper operand line still continues past the blank, as does a closer
// at the region's own width. A `}` with no opener in the walk closes the
// enclosing block, which holds statements, so it proves statement level
// instead. End of input or `;` proves statement level too. An `@` proves
// a definition follows, which is postfix even inside brackets, since
// annotations never start operands.
// Returns whether the operand search continues, and records the verdict
// for the caller: the walk consumed the lexer, so the caller must use
// `nested_operand_ok` instead of re-reading the new position.
static bool blank_nested_operand(TSLexer *lexer, Scanner *scanner) {
  int depth = 0;
  int brace_depth = 0;
  int32_t prev = '\n';
  bool saw_operand = false;
  bool operand_ok = false;
  // The indentation region active where the blank sits, if any, with the
  // current statement's column and the next significant line's column. A
  // blank at the statement's own level inside the region starts a new
  // statement there; a deeper line continues the operand past the blank.
  int16_t region = scanner->indents.size == 0
                       ? -1
                       : indent_width(scanner->indents.contents[scanner->indents.size - 1]);
  int16_t statement = scanner->statement_indent;
  int16_t next_column = -1;
  if (region != -1) {
    while (is_space(lexer->lookahead)) {
      advance(lexer);
    }
    if (lexer->eof(lexer)) {
      scanner->nested_ready = 0;
      return false;
    }
    next_column = (int16_t)lexer->get_column(lexer);
  }
  for (;;) {
    if (lexer->eof(lexer)) {
      scanner->nested_ready = 0;
      return false;
    }
    int32_t c = lexer->lookahead;
    // Only parentheses and brackets disable newline separation. Braces
    // hold statements, so an unmatched `}` closes the enclosing block
    // and ends the search; inner balanced pairs ride through unchanged.
    if (c == '(' || c == '[') {
      depth++;
      saw_operand = true;
      operand_ok = true;
      advance(lexer);
      prev = c;
      continue;
    }
    if (c == ')' || c == ']') {
      // The columns are only needed for the unmatched closer, and
      // get_column rescans, so read the closer's only when no opener in
      // the walk pairs it.
      int16_t closer_column = -1;
      if (depth == 0 && region != -1) {
        closer_column = (int16_t)lexer->get_column(lexer);
      }
      depth--;
      advance(lexer);
      prev = c;
      if (depth < 0) {
        // An indented block holds statements even as a call argument: when
        // the post-blank line sits at the statement's own level inside the
        // region yet the closer sits below that region, the blank separated
        // the region's statements (`identity(\n  if true then\n    a +\n\n
        // b\n)` leaves `a +` postfix). A deeper operand line still
        // continues past the blank (`g(a +\n\n      b\n)` stays infix even
        // with the `)` at column zero), as does a closer met at the
        // region's own width.
        if (region != -1 && next_column >= region && next_column <= statement &&
            closer_column < region) {
          scanner->nested_ready = 0;
          return false;
        }
        scanner->nested_ready = 1;
        scanner->nested_operand_ok = saw_operand && operand_ok ? 1 : 0;
        return saw_operand && operand_ok;
      }
      continue;
    }
    // A `{` opens an inner block whose `}` pairs with it below; a `}`
    // with no opener closes the enclosing block, so the blank separated
    // statements. Neither proves an operand the way `(` and `[` do.
    if (c == '{') {
      brace_depth++;
      advance(lexer);
      prev = c;
      continue;
    }
    if (c == '}') {
      if (brace_depth == 0) {
        scanner->nested_ready = 0;
        return false;
      }
      brace_depth--;
      advance(lexer);
      prev = c;
      continue;
    }
    if (c == ';' || c == '@') {
      scanner->nested_ready = 0;
      return false;
    }
    if (!saw_operand && !is_space(c) && c != '\n' && c != '\r') {
      // Classify the operand the way the caller would: a unary operator
      // or an allowed word continues; anything else ends the search. A
      // rejected first word can never turn into an infix continuation —
      // a `,` ends the argument (`f(a +\n\n, g(b))` keeps `+` postfix),
      // a tail or definition word opens no operand — so the search ends
      // here instead of walking the rest of the block for a bracket
      // that cannot prove anything across it.
      saw_operand = true;
      if (is_op_char(c)) {
        char op[4] = {0};
        int len = read_op_chars(lexer, op);
        operand_ok = is_unary_op(op, len);
        prev = ' ';
        if (!operand_ok) {
          scanner->nested_ready = 0;
          return false;
        }
      } else if (is_close_or_separator(c)) {
        scanner->nested_ready = 0;
        return false;
      } else {
        char word[sizeof "protected"];
        int len = read_word(lexer, word, (int)sizeof word, NULL);
        if (len > 0 &&
            word_in(word, statement_words,
                    sizeof(statement_words) / sizeof(statement_words[0])) &&
            brace_depth == 0) {
          scanner->nested_ready = 0;
          return false;
        }
        operand_ok = !word_is_expression_tail_word(word, len);
        prev = (c >= '0' && c <= '9') ? '0' : c;
        if (!operand_ok) {
          scanner->nested_ready = 0;
          return false;
        }
      }
      continue;
    }
    // A quotation's brackets are real nesting delimiters: grammar.js reads
    // `'[...]` and `'{...}` as quote_expressions, so the `[` or `{` after
    // a `'` must reach the depth proof instead of being swallowed as a
    // quote tail. Before, the quotation's `]` paired with the call's `(`,
    // and the call's real `)` misproved an infix continuation
    // (`a +\n\n foo('[Int])` lost its postfix read). A character literal
    // (`'['`, `'{'`) stays opaque: its bracket is content, so only a
    // bracket with no immediate closer counts.
    if (c == '\'') {
      advance(lexer);
      int32_t quoted = lexer->lookahead;
      if (quoted == '[' || quoted == '{') {
        advance(lexer);
        if (lexer->lookahead == '\'') {
          advance(lexer);
          prev = '\'';
        } else if (quoted == '[') {
          depth++;
          saw_operand = true;
          operand_ok = true;
          prev = '[';
        } else {
          brace_depth++;
          prev = '{';
        }
        continue;
      }
      skip_char_or_quote_tail(lexer);
      prev = c;
      continue;
    }
    // An XML node is opaque to the nesting proof: a `)` in element text
    // (`<x>)</x>`) or in a standalone comment, CDATA section, or
    // processing instruction (`<!-- ) -->`) pairs nothing in Scala, so
    // only a delimiter outside markup proves nesting. `<` opens one
    // only where an operand can start; after an operand it is the
    // less-than operator (`f(a<b)`), and `<=`, `<-`, `<:` never open one.
    if (c == '<' && !walk_lt_ends_operand(prev)) {
      advance(lexer);
      prev = '<';
      if (is_xml_name_start(lexer->lookahead)) {
        skip_xml_literal(lexer, &prev);
      } else {
        skip_xml_standalone(lexer, &prev);
      }
      continue;
    }
    skip_group_char(lexer, &prev);
  }
}

// Blanks and then something that can be the right operand.
static bool operand_follows(TSLexer *lexer, Scanner *scanner) {
  if (!advance_past_blanks(lexer) || !has_operand(lexer, scanner)) {
    return false;
  }
  if (scanner->nested_ready) {
    // The blank sat inside brackets: the operand verdict was taken at
    // the real operand, and the proof consumed the lexer past it.
    scanner->nested_ready = 0;
    return scanner->nested_operand_ok;
  }
  if (is_op_char(lexer->lookahead)) {
    char op[4] = {0};
    int len = read_op_chars(lexer, op);
    // This also covers the symbolic keywords, none of which is unary.
    return is_unary_op(op, len);
  }
  return operand_word_allowed(lexer);
}

// The right operand of a leading infix operator alone on its line, at column
// `op_column`. As in scalac's isLeadingInfixOperator, the next line must not
// be blank, must be at least as deep as the operator, and must start an
// operand.
static bool operand_on_next_line(TSLexer *lexer, uint32_t op_column, Scanner *scanner) {
  if (lexer->lookahead == '\r') {
    advance(lexer);
  }
  if (lexer->lookahead == '\n') {
    advance(lexer);
  }
  uint32_t width = 0;
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
    advance(lexer);
    width++;
  }
  if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
      lexer->lookahead == '\r' || width < op_column || !has_operand(lexer, scanner)) {
    return false;
  }
  if (scanner->nested_ready) {
    scanner->nested_ready = 0;
    return scanner->nested_operand_ok;
  }
  if (is_op_char(lexer->lookahead)) {
    char op[4] = {0};
    int len = read_op_chars(lexer, op);
    return is_unary_op(op, len);
  }
  return operand_word_allowed(lexer);
}

// Returns true if the lookahead starts a leading infix operator — a symbolic
// operator or back-ticked identifier followed by whitespace and then an
// operand. Such a line is a continuation of the previous expression, so
// neither AUTOMATIC_SEMICOLON nor OUTDENT should fire ahead of it. Advances
// the lexer; the caller must not rely on position. A name ending in operator
// characters is one too, but it is left out here because the OUTDENT caller
// reads a word of its own right after this call. `alone`, when asked for,
// reports an operator alone on its line, whose operand is on the next one.
static bool is_leading_infix_continuation(TSLexer *lexer, bool *alone, Scanner *scanner) {
  if (alone != NULL) {
    *alone = false;
  }
  if (is_op_char(lexer->lookahead)) {
    uint32_t column = lexer->get_column(lexer);
    char op[4] = {0};
    int len = read_op_chars(lexer, op);
    if (is_symbolic_keyword(op, len)) {
      return false;
    }
    // An operator alone on its line takes its operand from the next one.
    if (lexer->lookahead == '\n' || lexer->lookahead == '\r') {
      if (alone != NULL) {
        *alone = true;
      }
      return operand_on_next_line(lexer, column, scanner);
    }
    return operand_follows(lexer, scanner);
  }
  if (lexer->lookahead == '`') {
    advance(lexer);
    while (lexer->lookahead != '`' && !lexer->eof(lexer)) {
      advance(lexer);
    }
    if (lexer->lookahead != '`') {
      return false;
    }
    advance(lexer);
    return operand_follows(lexer, scanner);
  }
  return false;
}

// The region test of scalac's isLeadingInfixOperator, for the region at
// `index`. It is only applied to an operator alone on its line or to case
// clauses, since a definition body cannot take the operator once it closes.
static bool region_keeps_operator(Scanner *scanner, uint32_t index,
                                  int16_t width, bool alone) {
  int16_t entry = scanner->indents.contents[index];
  int16_t outer =
      index >= 1 ? indent_width(scanner->indents.contents[index - 1]) : -1;
  return !(alone || (entry & (CASE_INDENT_FLAG | CASE_BODY_FLAG))) ||
         width > outer;
}

// Walks the rest of the line, tracking bracket depth and skipping strings,
// characters, back-ticks and comments. Reports whether the line ends in a
// depth-0 `then`/`do`, whether one appears at all, and whether it carries a
// depth-0 `=>` (Scala 2 `⇒`).
typedef struct {
  bool ends_conditional;
  bool has_conditional_end;
  bool has_case_arrow;
  bool closes_bracket;
} LineScan;

static LineScan scan_rest_of_line(TSLexer *lexer) {
  int depth = 0;
  LineScan r = {false, false, false, false};
  while (!lexer->eof(lexer) && lexer->lookahead != '\n' &&
         lexer->lookahead != '\r') {
    int32_t c = lexer->lookahead;
    if (c == ' ' || c == '\t') {
      advance(lexer);
    } else if (c == '(' || c == '[' || c == '{') {
      depth++;
      r.ends_conditional = false;
      advance(lexer);
    } else if (c == ')' || c == ']' || c == '}') {
      depth--;
      if (depth < 0) {
        r.closes_bracket = true;
      }
      r.ends_conditional = false;
      advance(lexer);
    } else if (c == '"' || c == '`') {
      // A string or a back-ticked identifier; only a string honours escapes.
      r.ends_conditional = false;
      advance(lexer);
      skip_delimited(lexer, c, c == '"');
    } else if (c == '\'') {
      r.ends_conditional = false;
      advance(lexer);
      int32_t quoted = skip_char_or_quote_tail(lexer);
      if (quoted == '(' || quoted == '[' || quoted == '{') {
        depth++;
      } else if (quoted == ')' || quoted == ']' || quoted == '}') {
        depth--;
      }
    } else if (c == '/') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        break;  // rest of the line is a comment
      }
      if (lexer->lookahead == '*') {
        advance(lexer);
        if (!consume_block_comment_body_on_line(lexer)) {
          break;  // the comment runs past the line end
        }
      } else {
        r.ends_conditional = false;  // a lone '/' is code
      }
    } else if (c == 0x21D2) {  // `⇒`, the Scala 2 spelling of `=>`
      if (depth == 0) {
        r.has_case_arrow = true;
      }
      r.ends_conditional = false;
      advance(lexer);
    } else if (is_op_char(c)) {
      bool starts_eq = c == '=';
      advance(lexer);
      bool second_gt = lexer->lookahead == '>';
      int extra = 0;
      while (is_op_char(lexer->lookahead)) {
        advance(lexer);
        extra++;
      }
      // A plain `=>` at depth 0, not `==>` or `=>>`.
      if (depth == 0 && starts_eq && second_gt && extra == 1) {
        r.has_case_arrow = true;
      }
      r.ends_conditional = false;
    } else if (is_word_start(c)) {
      char word[sizeof "then"];
      int len = read_word(lexer, word, (int)sizeof word, NULL);
      r.ends_conditional = depth == 0 && len > 0 &&
                           (strcmp(word, "then") == 0 || strcmp(word, "do") == 0);
      r.has_conditional_end |= r.ends_conditional;
    } else {
      r.ends_conditional = false;
      advance(lexer);
    }
  }
  return r;
}

// Consumes `digit (digit | '_' digit)*`. Sets *saw_sep if a separator appears.
static bool consume_digit_group(TSLexer *lexer, bool *saw_sep) {
  if (lexer->lookahead < '0' || lexer->lookahead > '9') {
    return false;
  }
  advance(lexer);
  for (;;) {
    if (lexer->lookahead >= '0' && lexer->lookahead <= '9') {
      advance(lexer);
    } else if (lexer->lookahead == '_') {
      advance(lexer);
      if (lexer->lookahead < '0' || lexer->lookahead > '9') {
        return false;
      }
      if (saw_sep) {
        *saw_sep = true;
      }
      advance(lexer);
    } else {
      return true;
    }
  }
}

// Lexes a floating point literal whose integer part uses digit separators, e.g.
// `1_000.5`. The internal regex cannot. After an underscore-containing group
// its DFA loses the transition to the following `.`.
static bool scan_float_with_separator(TSLexer *lexer) {
  bool int_sep = false;
  if (!consume_digit_group(lexer, &int_sep)) {
    return false;
  }
  // Only the integer-part separator is ours. Without one the internal lexer
  // lexes the number, so bail before walking the fraction and exponent.
  if (!int_sep) {
    return false;
  }
  bool is_float = false;
  if (lexer->lookahead == '.') {
    advance(lexer);
    if (!consume_digit_group(lexer, NULL)) {
      return false;
    }
    is_float = true;
  }
  if (lexer->lookahead == 'e' || lexer->lookahead == 'E') {
    advance(lexer);
    if (lexer->lookahead == '+' || lexer->lookahead == '-') {
      advance(lexer);
    }
    if (!consume_digit_group(lexer, NULL)) {
      return false;
    }
    is_float = true;
  }
  if (lexer->lookahead == 'd' || lexer->lookahead == 'D' ||
      lexer->lookahead == 'f' || lexer->lookahead == 'F') {
    advance(lexer);
    is_float = true;
  }
  // A bare integer with separators (`1_000`) is the internal lexer's job.
  if (!is_float) {
    return false;
  }
  lexer->mark_end(lexer);
  lexer->result_symbol = FLOATING_POINT_WITH_SEPARATORS;
  return true;
}

static inline void debug_indents(Scanner *scanner) {
  LOG("    indents(%d): ", scanner->indents.size);
  for (unsigned i = 0; i < scanner->indents.size; i++) {
    LOG("%d ", scanner->indents.contents[i]);
  }
  LOG("\n");
}

static bool scan_impl(void *payload, TSLexer *lexer,
                      const bool *valid_symbols);

bool tree_sitter_scala_external_scanner_scan(void *payload, TSLexer *lexer,
                                             const bool *valid_symbols) {
  Scanner *scanner = (Scanner *)payload;
  bool res = scan_impl(payload, lexer, valid_symbols);
  // Track whether the last returned token was a fewer-braces colon. Comments
  // in between keep the flag. A false return does not persist state anyway.
  if (res) {
    // The empty-body colon is a fewer-braces colon too: the end marker on
    // the next significant line still needs its trivial-end semicolon.
    if (lexer->result_symbol == COLON_EOL ||
        lexer->result_symbol == EMPTY_BODY_COLON) {
      scanner->after_colon_eol = 1;
    } else if (lexer->result_symbol != BLOCK_COMMENT) {
      scanner->after_colon_eol = 0;
    }
  }
  return res;
}

static bool scan_impl(void *payload, TSLexer *lexer,
                      const bool *valid_symbols) {
  #ifdef DEBUG
  {
    if (valid_symbols[ERROR_SENTINEL]) {
      LOG("entering tree_sitter_scala_external_scanner_scan. ERROR_SENTINEL is valid\n");
    } else {
      char debug_str[1024] = "entering tree_sitter_scala_external_scanner_scan valid symbols: ";
      for (unsigned i = 0; i < ERROR_SENTINEL; i++) {
        if (valid_symbols[i]) {
          strcat(debug_str, token_name[i]);
          strcat(debug_str, ", ");
        }
      }
      strcat(debug_str, "\n");
      LOG("%s", debug_str);
    }
  }
  #endif

  // The `>` of a using directive. It is immediate after the `//`, so this has
  // to run before the blanks are skipped below.
  if (valid_symbols[USING_DIRECTIVE_START] && !valid_symbols[ERROR_SENTINEL] &&
      lexer->lookahead == '>') {
    advance(lexer);
    lexer->mark_end(lexer);
    advance_past_blanks(lexer);
    if (!scan_word(lexer, "using")) {
      return false;
    }
    lexer->result_symbol = USING_DIRECTIVE_START;
    LOG("    USING_DIRECTIVE_START\n");
    return true;
  }

  // The grammar takes this `?` only in front of a type lambda, so the bracket
  // has to be here before the word is handed over. The blanks are skipped
  // rather than advanced, which keeps them out of the token.
  if (valid_symbols[WILDCARD_BOUND_START] && !valid_symbols[ERROR_SENTINEL]) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      skip(lexer);
    }
  }
  if (valid_symbols[WILDCARD_BOUND_START] && !valid_symbols[ERROR_SENTINEL] &&
      lexer->lookahead == '?') {
    advance(lexer);
    lexer->mark_end(lexer);
    advance_past_blanks(lexer);
    if (lexer->lookahead != '<' && lexer->lookahead != '>') {
      return false;
    }
    advance(lexer);
    if (lexer->lookahead != ':') {
      return false;
    }
    advance(lexer);
    advance_past_blanks(lexer);
    if (lexer->lookahead != '[') {
      return false;
    }
    lexer->result_symbol = WILDCARD_BOUND_START;
    LOG("    WILDCARD_BOUND_START\n");
    return true;
  }

  Scanner *scanner = (Scanner *)payload;
  int16_t prev = scanner->indents.size > 0 ? *array_back(&scanner->indents) : -1;
  int16_t prev_width = indent_width(prev);
  // scalac measures a case clause's body against the case region, which the
  // stack holds for indented cases only: braces push no region, so in braces
  // the body opens no region either.
  bool case_body_start = valid_symbols[CASE_BODY_INDENT] &&
                         !valid_symbols[ERROR_SENTINEL] && prev != -1 &&
                         (prev & CASE_INDENT_FLAG);
  bool indent_valid = valid_symbols[INDENT] || case_body_start;
  int16_t newline_count = 0;
  int16_t indentation_size = 0;

  while (is_space(lexer->lookahead)) {
    if (lexer->lookahead == '\n') {
      newline_count++;
      indentation_size = 0;
    }
    else {
      indentation_size++;
    }
    skip(lexer);
  }

  // COMMA_OUTDENT is a distinct token so tree-sitter only makes it valid
  // where comma termination is expected (colon_argument,
  // _indentable_expression).
  if (valid_symbols[COMMA_OUTDENT] && lexer->lookahead == ',' && prev != -1) {
    lexer->mark_end(lexer);
    // Error recovery makes every symbol valid, so keep the eager pop there.
    if (!valid_symbols[ERROR_SENTINEL]) {
      advance(lexer);
      bool ends_line = false;
      for (;;) {
        advance_past_blanks(lexer);
        if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
            lexer->lookahead == '\r') {
          ends_line = true;
          break;
        }
        if (lexer->lookahead != '/') {
          break;
        }
        advance(lexer);
        if (lexer->lookahead == '/') {
          ends_line = true;  // line comment runs to the line end
          break;
        }
        if (lexer->lookahead != '*') {
          break;  // a lone '/' is code
        }
        advance(lexer);
        consume_block_comment_body(lexer);
      }
      // POSTFIX_OP is offered only where an operand just ended, so the comma
      // separates arguments rather than continuing a list of names. The closer
      // catches what is left, where no operand ended before the comma.
      if (!ends_line && !valid_symbols[POSTFIX_OP] &&
          !scan_rest_of_line(lexer).closes_bracket) {
        return false;
      }
      // scalac closes an indentation region at a comma only inside brackets.
      // A comma after a parent in an `extends` clause, where `with` or
      // `derives` could come instead, separates parents: with the next
      // parent on a deeper line, as `extends A,` + `B:` inside `object O:`,
      // the region stays open.
      if (ends_line && (valid_symbols[WITH] || valid_symbols[DERIVES]) &&
          next_line_column(lexer) > prev_width) {
        return false;
      }
    }
    if (scanner->indents.size > 0) {
      array_pop(&scanner->indents);
    }
    lexer->result_symbol = COMMA_OUTDENT;
    return true;
  }

  // Closes a same-width case region mid-cascade after a deeper region popped and
  // the line sits at this region's width. It stays open only for another `case`
  // clause, and returning false is safe because `case` is the only token that can
  // follow. The column check guards against a stale last_indentation_size when
  // intervening states emit no external token. Mid-cascade the scan starts at
  // the line's first token, so a scan that crossed a line break is on a later
  // line, which can share the column by chance.
  if (valid_symbols[OUTDENT] && !valid_symbols[ERROR_SENTINEL] &&
      newline_count == 0 && scanner->last_indentation_size != -1 &&
      at_case_region_width(prev, scanner->last_indentation_size) &&
      (lexer->eof(lexer)
           ? scanner->last_column == -1
           : (int16_t)lexer->get_column(lexer) == scanner->last_column)) {
    lexer->mark_end(lexer);
    if (is_case_clause_intro(lexer)) {
      return false;
    }
    array_pop(&scanner->indents);
    LOG("    pop\n");
    LOG("    OUTDENT (same-width case region, cascade)\n");
    lexer->result_symbol = OUTDENT;
    return true;
  }

  // Before advancing the lexer, check if we can double outdent
  if (
      valid_symbols[OUTDENT] &&
      (
        lexer->lookahead == 0 ||
        (
          prev != -1 &&
          (
            lexer->lookahead == ')' ||
            lexer->lookahead == ']' ||
            lexer->lookahead == '}'
          )
        ) ||
        (
          scanner->last_indentation_size != -1 &&
          prev != -1 &&
          scanner->last_indentation_size < prev_width
        )
      )
  ) {
    if (scanner->indents.size > 0) {
        array_pop(&scanner->indents);
    }
    LOG("    pop\n");
    LOG("    OUTDENT\n");
    lexer->result_symbol = OUTDENT;
    return true;
  }
  scanner->last_indentation_size = -1;

  // True when the line is deeper than the current region. An empty stack has
  // prev_width == -1, so any width counts as deeper. A same-width line right
  // after a fewer-braces colon also opens a block (the body may sit there).
  bool indent_geometry =
      indentation_size > prev_width ||
      (scanner->after_colon_eol && indentation_size == prev_width);
  if (
      indent_valid &&
      newline_count > 0 &&
      // An indented block cannot start with a closing delimiter, e.g. the
      // `}` after an empty-bodied lambda: `foo { x =>` + newline + `}`.
      lexer->lookahead != '}' &&
      lexer->lookahead != ')' &&
      lexer->lookahead != ']' &&
      (
        indent_geometry ||
        // A comment at exactly the region width can hide a deeper line
        // behind it. Probe it and let the code's column decide below.
        (indentation_size == prev_width && lexer->lookahead == '/')
      )
  ) {
    lexer->mark_end(lexer);
    switch (check_comment_at_layout(lexer, valid_symbols)) {
      case COMMENT_LEXED: return true;
      case COMMENT_ABORT: return false;
      case COMMENT_SAME_LINE_CODE: {
        // The line's content starts after the comment; its column is the
        // effective indentation (`if x then` + `  /* c */ body`).
        int16_t effective = (int16_t)lexer->get_column(lexer);
        if (effective > prev_width) {
          indentation_size = effective;
          break;
        }
        // The code does not open a block after all, so lex the comment.
        return finish_block_comment(lexer);
      }
      case COMMENT_NONE:
        if (!indent_geometry) {
          return false;  // entered only to probe a comment; this is code
        }
        break;
    }
    // An indented block cannot start with else/catch/finally, nor with
    // yield/do, which belong to an enclosing `for (...)` whose body is also
    // indentable. Read the word whole so a partial match cannot mislead.
    int16_t entry = indentation_size;
    switch (lexer->lookahead) {
      case 'e': case 'c': case 'f': case 'y': case 'd': {
        static const char *const block_opening_stoppers[] = {
            "else", "catch", "finally", "yield", "do"};
        char word[sizeof "finally"];
        int len = read_word(lexer, word, (int)sizeof word, NULL);
        if (len > 0 &&
            word_in(word, block_opening_stoppers,
                    sizeof(block_opening_stoppers) /
                        sizeof(block_opening_stoppers[0]))) {
          // The keyword belongs to an enclosing construct. Where its gate is
          // valid and the word is a gated one, emit it (zero width: mark_end
          // ran above) so the keyword can shift; otherwise no block opens
          // here. `do` stays ungated: it can start a statement, and gate
          // validity blends in from unrelated GLR forks.
          static const char *const gated_stoppers[] = {"else", "catch",
                                                       "finally", "yield"};
          if (valid_symbols[CONTROL_TAIL_GATE] &&
              word_in(word, gated_stoppers,
                      sizeof(gated_stoppers) / sizeof(gated_stoppers[0]))) {
            lexer->result_symbol = CONTROL_TAIL_GATE;
            return true;
          }
          return false;
        }
        // scalac's trivial end. After a colon at the end of a line, a line
        // that starts with an end marker closes an empty body.
        if (scanner->after_colon_eol && valid_symbols[AUTOMATIC_SEMICOLON] &&
            len == 3 && strcmp(word, "end") == 0 && name_follows_word(lexer)) {
          scanner->statement_indent = indentation_size;
          lexer->result_symbol = AUTOMATIC_SEMICOLON;
          return true;
        }
        // The same-width `case` close at the bottom of scan() compares the
        // line with the enclosing region, but the `match` may not sit at that
        // region's width: at top level the stack is empty, and braces push no
        // region, so in `object O:` + `def f = {` + `v match` + `case ...`
        // the `match` and its cases share a column the stack never saw. Flag
        // the region here instead. In a case region every line at its width
        // is another clause, so the flag only matters where the clauses end,
        // as at `end match`. The arrow rules out an enum `case Foo`, which
        // has none and must not open a case region.
        if (len == 4 &&
            strcmp(word, "case") == 0 && !is_case_definition_word(lexer)) {
          // A case body cannot start with a case clause: after `case 0 =>`
          // the line is the next clause, even one whose pattern runs onto
          // later lines, as `case '[` + `type t` + `] =>`.
          if (case_body_start) {
            return false;
          }
          if (scan_rest_of_line(lexer).has_case_arrow) {
            entry |= CASE_INDENT_FLAG;
          }
        }
        break;
      }
      case '(':
        // scalac reads a deeper line that starts with `(` as a continuation.
        // Where a definition can follow but an expression cannot, this is the
        // next clause of an extension, as `extension (x: A)` + `(using B)`.
        if (valid_symbols[INFIX_MODIFIER] &&
            !valid_symbols[SIMPLE_STRING_START]) {
          return false;
        }
        break;
      case '|':
      case '&':
        // Nor with a leading `|`/`&` infix operator, which continues the
        // previous expression. Only these two run here, and not after a colon,
        // where the line can only be the body.
        if (!scanner->after_colon_eol && is_leading_infix_continuation(lexer, NULL, scanner)) {
          return false;
        }
        break;
      default:
        break;
    }
    if (case_body_start) {
      entry |= CASE_BODY_FLAG;
    }
    array_push(&scanner->indents, entry);
    scanner->statement_indent = indentation_size;
    lexer->result_symbol = case_body_start ? CASE_BODY_INDENT : INDENT;
    LOG("    INDENT\n");
    return true;
  }

  // This saves the indentation_size and newline_count so it can be used
  // in subsequent calls for multiple outdent or auto-semicolon.
  // A same-width case region also closes on a line at its own width when
  // that line does not start another `case` clause.
  bool case_region_close =
      newline_count > 0 && at_case_region_width(prev, indentation_size);
  if (valid_symbols[OUTDENT] &&
      (lexer->lookahead == 0 ||
      (
        newline_count > 0 &&
        prev != -1 &&
        indentation_size < prev_width
      ) ||
      case_region_close
      )
  ) {
    lexer->mark_end(lexer);
    bool past_comments = false;
    switch (check_comment_at_layout(lexer, valid_symbols)) {
      case COMMENT_LEXED: return true;
      case COMMENT_ABORT: {
        // A comment is lexed before the region closes, so it lands inside
        // the region. For a case body, close the region before the comment
        // when the code after it is outside the body too, so a comment at
        // the `case` column sits between the clauses.
        if (prev == -1 || !(prev & CASE_BODY_FLAG)) {
          return false;
        }
        int16_t column = code_column_past_comments(lexer);
        if (column != -1 && column >= prev_width) {
          return false;
        }
        past_comments = true;
        if (column != -1) {
          indentation_size = column;
        }
        break;
      }
      case COMMENT_SAME_LINE_CODE: {
        // The line's content starts after the comment; its column is the
        // effective indentation (` /** doc */ override def f...` inside a
        // braced body must not close the region at the comment's column).
        int16_t effective = (int16_t)lexer->get_column(lexer);
        if (effective < prev_width) {
          indentation_size = effective;
          break;
        }
        // Not an outdent after all. The automatic semicolon has its own
        // suppression rules, so lex the comment and let the next scan
        // decide, carrying the newline through the recovery below.
        scanner->last_newline_count = newline_count;
        scanner->last_column = effective;
        scanner->last_char = (int16_t)(lexer->lookahead & 0x7FFF);
        return finish_block_comment(lexer);
      }
      case COMMENT_NONE: break;
    }
    scanner->last_indentation_size = indentation_size;
    scanner->last_newline_count = newline_count;
    if (lexer->eof(lexer)) {
      scanner->last_column = -1;
      scanner->last_char = 0;
    } else {
      scanner->last_column = (int16_t)lexer->get_column(lexer);
      scanner->last_char = (int16_t)(lexer->lookahead & 0x7FFF);
    }
    // Keep the indented block open when the next line starts with a leading
    // infix operator, which continues the previous expression. But a line
    // ending in depth-0 `then`/`do` closes the regions up to its conditional.
    bool alone = false;
    bool infix = lexer->lookahead != 0 &&
                 is_leading_infix_continuation(lexer, &alone, scanner) &&
                 !scan_rest_of_line(lexer).ends_conditional;
    uint32_t top = scanner->indents.size - 1;
    if (infix && region_keeps_operator(scanner, top, indentation_size, alone)) {
      return false;
    }
    // scalac closes a case body's region here, but the operator then
    // continues the body's expression when the case region keeps it, so the
    // body takes the operator, as `case _ =>` + `  b` + `|| c` reads `b || c`.
    if (infix && (scanner->indents.contents[top] & CASE_BODY_FLAG) &&
        top >= 1 &&
        region_keeps_operator(scanner, top - 1, indentation_size, alone)) {
      return false;
    }
    // A same-width `case` line continues the case region instead.
    if (case_region_close && is_case_clause_intro(lexer)) {
      return false;
    }
    // The cascade of outdents stops at the region that keeps the operator.
    if (infix && top >= 1 &&
        indentation_size < indent_width(scanner->indents.contents[top - 1]) &&
        region_keeps_operator(scanner, top - 1, indentation_size, alone)) {
      scanner->last_indentation_size = -1;
    }
    // The comment comes next, so the line's saved position is not the
    // current one: its other regions close after the comment.
    if (past_comments) {
      scanner->last_indentation_size = -1;
    }
    if (scanner->indents.size > 0) {
      array_pop(&scanner->indents);
    }
    LOG("    pop\n");
    LOG("    OUTDENT\n");
    lexer->result_symbol = OUTDENT;
    return true;
  }

  // This scan did not measure the line's indentation when the count below
  // is recovered, so that case takes the saved column.
  int16_t line_indent = indentation_size;

  // Recover newline_count from the outdent reset. Skipped when this scan
  // crossed a newline itself, because the saved count belongs to an
  // earlier line at the same column.
  // Nothing to recover when the count is zero, and get_column costs a rescan
  // of the line, so gate the whole test on it.
  if (scanner->last_newline_count > 0) {
    bool is_eof = lexer->eof(lexer);
    if (
        (is_eof && scanner->last_column == -1) ||
        (!is_eof && newline_count == 0 &&
         (int16_t)(lexer->lookahead & 0x7FFF) == scanner->last_char &&
         lexer->get_column(lexer) == (uint32_t)scanner->last_column)
    ) {
      newline_count += scanner->last_newline_count;
      if (!is_eof) {
        line_indent = scanner->last_column;
      }
    }
  }
  scanner->last_newline_count = 0;

  // END_KEYWORD is only valid right after the semicolon the grammar puts
  // in front of a marker. Emit it when the tag word confirms the marker
  // shape.
  if (valid_symbols[END_KEYWORD] && !valid_symbols[ERROR_SENTINEL] &&
      (lexer->lookahead == 'e' || lexer->lookahead == ';')) {
    // scalac takes a marker after any run of separators (statSepOrEnd), so
    // lines of semicolons before one are skipped like blanks.
    bool line_start = true;
    while (lexer->lookahead == ';' || is_space(lexer->lookahead)) {
      if (lexer->lookahead == ';') {
        line_start = false;
      } else if (lexer->lookahead == '\n') {
        line_start = true;
      }
      skip(lexer);
    }
    if (line_start && scan_word(lexer, "end") && name_follows_word(lexer)) {
      lexer->mark_end(lexer);
      lexer->result_symbol = END_KEYWORD;
      return true;
    }
    return false;
  }

  // Runs before the plain semicolon below, so the header break wins where the
  // parser offers it.
  if (valid_symbols[DEF_SEMICOLON] && !valid_symbols[ERROR_SENTINEL] &&
      newline_count > 0 &&
      (lexer->lookahead == '(' || lexer->lookahead == '[' ||
       lexer->lookahead == ':')) {
    lexer->mark_end(lexer);
    lexer->result_symbol = DEF_SEMICOLON;
    LOG("    DEF_SEMICOLON\n");
    return true;
  }

  if (valid_symbols[AUTOMATIC_SEMICOLON] && newline_count > 0) {
    // AUTOMATIC_SEMICOLON should not be issued in the middle of expressions
    // Thus, we exit this branch when encountering comments, else/catch clauses, etc.

    lexer->mark_end(lexer);
    lexer->result_symbol = AUTOMATIC_SEMICOLON;
    // The next statement starts on this line. Kept only if the semicolon
    // is: tree-sitter restores the state when the scan returns false.
    int16_t statement_indent = scanner->statement_indent;
    scanner->statement_indent = line_indent;

    // A `{` on the next line, deeper than the statement, continues it as
    // a block argument, as in `f(a)` + `  { b => c }`. scalac reads it so
    // in Scala 3, which inserts no line break before a line deeper than
    // the region, and in Scala 2, which accepts a `{` after one line break
    // wherever it can continue the expression. POSTFIX_OP is offered only
    // where an operand just ended, which an import or a declaration isn't.
    bool deeper_operand_line =
        newline_count == 1 && line_indent > statement_indent &&
        valid_symbols[POSTFIX_OP] && !valid_symbols[ERROR_SENTINEL];
    if (lexer->lookahead == '{' && deeper_operand_line) {
      return false;
    }

    // Scala 3 continues a `(` or `[` line the same way (isContinuing). Braces
    // push no region, so statement_indent can be stale there, and it is
    // trusted only at the width of an indented block. In a condition the
    // line has to reach its end, as in `if xs.exists` + `  (p) then`. The
    // line scan moves the lexer, but such a line keeps the semicolon below
    // anyway.
    if ((lexer->lookahead == '(' || lexer->lookahead == '[') &&
        deeper_operand_line) {
      if (valid_symbols[OUTDENT] && statement_indent == prev_width) {
        return false;
      }
      if (valid_symbols[CONTROL_TAIL_GATE]) {
        return !scan_rest_of_line(lexer).has_conditional_end;
      }
    }

    // Probably, a multi-line field expression, e.g.
    // a
    //  .b
    //  .c
    if (lexer->lookahead == '.') {
      return false;
    }

    // A statement never ends right before a closing bracket, and marker
    // slots would otherwise ask for a semicolon here.
    if (lexer->lookahead == ')' || lexer->lookahead == ']' ||
        lexer->lookahead == ',') {
      return false;
    }

    // Same, and it keeps a braced else-if chain from forking one marker
    // head per nested if. A `}` line that continues with more code
    // (`} | Mate`) keeps the semicolon and the old reading of its tail. A
    // trailing comment counts as the line end.
    if (lexer->lookahead == '}') {
      advance(lexer);
      for (;;) {
        advance_past_blanks(lexer);
        if (lexer->lookahead == '}' || lexer->lookahead == ')' ||
            lexer->lookahead == ']') {
          advance(lexer);
          continue;
        }
        if (lexer->lookahead == '/') {
          advance(lexer);
          if (lexer->lookahead == '/') {
            return false;
          }
          if (lexer->lookahead == '*') {
            advance(lexer);
            consume_block_comment_body(lexer);
            continue;
          }
        }
        break;
      }
      if (lexer->lookahead == '\n' || lexer->lookahead == '\r' ||
          lexer->eof(lexer)) {
        return false;
      }
      return true;
    }

    // Single-line and multi-line comments
    if (lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        return false;
      }
      if (lexer->lookahead == '*' && valid_symbols[BLOCK_COMMENT]) {
        advance(lexer);
        // The suppression rules must also see code after the comment
        // (`/* c */ else 2` must not be split). Lex the comment and carry
        // the pending newline to the next scan through the recovery above.
        consume_block_comment_body(lexer);
        advance_past_blanks(lexer);
        if (!(lexer->lookahead == '\n' || lexer->lookahead == '\r' ||
              lexer->eof(lexer))) {
          scanner->last_newline_count = newline_count;
          scanner->last_column = (int16_t)lexer->get_column(lexer);
          scanner->last_char = (int16_t)(lexer->lookahead & 0x7FFF);
        }
        return finish_block_comment(lexer);
      }
      // A lone '/' falls through with the lexer advanced past it, matching
      // the old flow.
    }

    // A blank line still separates the statements, here and in the word
    // branch below.
    if (is_op_char(lexer->lookahead)) {
      char op[4] = {0};
      int len = read_op_chars(lexer, op);
      // No statement break before a symbolic keyword, which cannot start a
      // statement. `@` is the one that can, since it opens an annotation.
      if (is_symbolic_keyword(op, len)) {
        return len == 1 && op[0] == '@';
      }
      if (newline_count == 1 &&
          (lexer->lookahead == '\n' || lexer->lookahead == '\r'
               ? operand_on_next_line(lexer, (uint32_t)indentation_size, scanner)
               : operand_follows(lexer, scanner))) {
        return false;
      }
      return true;
    }
    if (lexer->lookahead == '`') {
      if (newline_count == 1 && is_leading_infix_continuation(lexer, NULL, scanner)) {
        return false;
      }
      return true;
    }

    // A keyword that continues the enclosing expression suppresses the
    // semicolon, even when several are valid at once. Names and keywords
    // start alike, so the word is read once here and matched whole.
    if (is_word_start(lexer->lookahead)) {
      char word[sizeof "finally"];
      bool underscore_tail = false;
      int len = read_word(lexer, word, (int)sizeof word, &underscore_tail);
      // A name whose last characters are operator ones is an operator too,
      // so a line starting with it continues the line above. See isOperator
      // in the reference scanner.
      if (underscore_tail && is_op_char(lexer->lookahead)) {
        while (is_op_char(lexer->lookahead)) {
          advance(lexer);
        }
        if (newline_count == 1 && operand_follows(lexer, scanner)) {
          return false;
        }
        return true;
      }
      if (len <= 0) {
        return true;
      }
      // The first three also open a control tail, whose gate is zero width
      // since mark_end ran above.
      static const struct {
        const char *word;
        TSSymbol symbol;
        bool gated;
      } continuing_words[] = {
        {"else", ELSE, true},
        {"catch", CATCH, true},
        {"finally", FINALLY, true},
        {"extends", EXTENDS, false},
        {"with", WITH, false},
        {"derives", DERIVES, false},
        {"uses", USES, false},
      };
      for (unsigned i = 0;
           i < sizeof(continuing_words) / sizeof(continuing_words[0]); i++) {
        bool gate =
            continuing_words[i].gated && valid_symbols[CONTROL_TAIL_GATE];
        // Validity first: it rules out most words without the comparison.
        if ((!gate && !valid_symbols[continuing_words[i].symbol]) ||
            strcmp(word, continuing_words[i].word) != 0) {
          continue;
        }
        if (gate) {
          lexer->result_symbol = CONTROL_TAIL_GATE;
          return true;
        }
        return false;
      }
      // A case clause line needs no separator, and suppressing it keeps
      // a long else-if chain from forking one marker head per nested if
      // right before it. A case definition keeps its separator, and so
      // does a clause line that closes an enclosing bracket, whose
      // separator belongs to the surrounding expression.
      if (strcmp(word, "case") == 0 && !is_case_definition_word(lexer)) {
        LineScan line = scan_rest_of_line(lexer);
        if (line.has_case_arrow && !line.closes_bracket) {
          return false;
        }
        return true;
      }
      // `match` is a reserved word that never starts a statement, so it
      // always continues the previous expression.
      if (strcmp(word, "match") == 0) {
        return false;
      }
    }

    return true;
  }

  // An else/catch/finally that is not directly shiftable must first close the
  // open indented region (a dedented `else` after a braceless match closes it),
  // and `erased` is the modifier when a name follows. Both read the word, so it
  // is read once here. Skipped during error recovery, where every symbol looks
  // valid.
  static const char *const block_closing_words[] = {"else", "catch", "finally"};
  bool outdent_arm =
      valid_symbols[OUTDENT] &&
      !valid_symbols[CONTROL_TAIL_GATE] &&
      newline_count == 0 &&
      prev != -1 &&
      (
        (lexer->lookahead == 'e' && !valid_symbols[ELSE]) ||
        (lexer->lookahead == 'c' && !valid_symbols[CATCH]) ||
        (lexer->lookahead == 'f' && !valid_symbols[FINALLY])
      );

  // Character first: it rules out most positions without the array load.
  bool modifier_arm = false;
  for (unsigned i = 0; i < soft_modifier_count; i++) {
    if (lexer->lookahead == soft_modifiers[i].first &&
        valid_symbols[soft_modifiers[i].symbol]) {
      modifier_arm = true;
      break;
    }
  }
  // The reader below cannot rewind, so `case` compares there rather than
  // scanning on its own and eating the start of another word.
  bool case_definition_arm =
      valid_symbols[CASE_DEFINITION_KEYWORD] && lexer->lookahead == 'c';
  if (!valid_symbols[ERROR_SENTINEL] &&
      (outdent_arm || modifier_arm || case_definition_arm)) {
    if (outdent_arm) {
      // OUTDENT is zero-width at the word, and the lexer cannot rewind once
      // read_word has consumed it.
      lexer->mark_end(lexer);
    }
    // Sized for the longest word above.
    char word[sizeof "transparent"];
    int len = read_word(lexer, word, (int)sizeof word, NULL);
    // read_word returns -1 when the word overflows the buffer, which would
    // otherwise leave a truncated prefix to compare against.
    if (len > 0) {
      if (case_definition_arm && strcmp(word, "case") == 0) {
        lexer->mark_end(lexer);
        if (is_case_definition_word(lexer)) {
          lexer->result_symbol = CASE_DEFINITION_KEYWORD;
          LOG("    CASE_DEFINITION_KEYWORD\n");
          return true;
        }
        return false;
      }
      TSSymbol modifier = 0;
      for (unsigned i = 0; i < soft_modifier_count; i++) {
        if (valid_symbols[soft_modifiers[i].symbol] &&
            strcmp(word, soft_modifiers[i].word) == 0) {
          modifier = soft_modifiers[i].symbol;
          break;
        }
      }
      if (modifier != 0) {
        // The modifier spans the word, unlike the zero-width OUTDENT.
        lexer->mark_end(lexer);
        bool follows;
        if (modifier == INLINE_MODIFIER) {
          follows = inline_modifier_follows(lexer);
        } else if (!valid_symbols[UPDATE_MODIFIER] &&
                   (modifier == ERASED_MODIFIER ||
                    modifier == CONSUME_MODIFIER ||
                    modifier == TRACKED_MODIFIER)) {
          follows = modifier_name_follows(lexer);
        } else {
          follows = declaration_modifier_follows(lexer, modifier);
        }
        if (follows) {
          lexer->result_symbol = modifier;
          return true;
        }
        return false;
      }
      if (outdent_arm &&
          word_in(word, block_closing_words,
                  sizeof(block_closing_words) / sizeof(block_closing_words[0]))) {
        if (scanner->indents.size > 0) {
          array_pop(&scanner->indents);
        }
        LOG("    pop\n");
        LOG("    OUTDENT (mid-line closing keyword)\n");
        lexer->result_symbol = OUTDENT;
        return true;
      }
    }
    // The lexer has advanced past the word; nothing else can match it.
    return false;
  }

  while (is_space(lexer->lookahead)) {
    if (lexer->lookahead == '\n') {
      newline_count++;
    }
    skip(lexer);
  }

  // XML mode (SLS §10) starts only where the grammar makes XML_TAG_START
  // valid and the `<` is immediately followed by a name-start character, so
  // `< b` and `<-`, `<:`, `<=` fall through to the regular operator tokens.
  if (valid_symbols[XML_TAG_START] && !valid_symbols[ERROR_SENTINEL] &&
      lexer->lookahead == '<') {
    advance(lexer);
    if (is_xml_name_start(lexer->lookahead)) {
      lexer->mark_end(lexer);
      lexer->result_symbol = XML_TAG_START;
      return true;
    }
    return false;
  }

  // A floating point literal whose integer part uses digit separators.
  if (valid_symbols[FLOATING_POINT_WITH_SEPARATORS] &&
      !valid_symbols[ERROR_SENTINEL] && lexer->lookahead >= '0' &&
      lexer->lookahead <= '9') {
    return scan_float_with_separator(lexer);
  }

  // `'op` — a symbolic quote literal whose operator ends in `/`. The
  // internal regex cannot rule a comment opener out after the `/` (no
  // lookahead), so only the trailing-slash spelling is emitted here; every
  // shorter name stays with the internal regex, which also keeps `'=`,
  // `'a'` and `'x` untouched.
  if (valid_symbols[OP_SYMBOL] && !valid_symbols[ERROR_SENTINEL] &&
      lexer->lookahead == '\'') {
    advance(lexer);
    int32_t c = lexer->lookahead;
    bool tail_slash = false;
    bool accepted = false;
    while (is_op_char(c) || c == '/' || is_unicode_op_char(c)) {
      if (c == '/') {
        advance(lexer);
        if (lexer->lookahead == '/' || lexer->lookahead == '*' ||
            lexer->lookahead == '\'') {
          // A comment opener ends the quote: `'x//c` is `'x` plus a line
          // comment, while a bare `'//` is the `//` symbol itself so that
          // trailing text errors the way scalac reads it.
          if (accepted) {
            lexer->result_symbol = OP_SYMBOL;
            return true;  // the mark ends the quote before the `/`
          }
          if (lexer->lookahead != '\'') {
            advance(lexer);
            lexer->mark_end(lexer);
            lexer->result_symbol = OP_SYMBOL;
            return true;
          }
          break;  // a char literal: the `/` is not taken
        }
        tail_slash = true;
      } else {
        tail_slash = false;
        accepted = true;
        advance(lexer);
      }
      lexer->mark_end(lexer);
      c = lexer->lookahead;
    }
    if (tail_slash) {
      lexer->result_symbol = OP_SYMBOL;
      return true;
    }
    return false;
  }

  // Right after `enum`, a symbolic word may be the definition's name. The
  // Scala 2 reading of `enum` as an identifier also admits an infix operator
  // there, which the internal lexer would pick. The name wins only when an
  // enum header follows it (`enum =:=[A, B] {`); otherwise `enum + 1` stays
  // an infix expression. A `/` may open a comment, so names with one go to
  // the internal lexer.
  if (valid_symbols[NAME_GATE] && valid_symbols[OP_NAME] &&
      !valid_symbols[ERROR_SENTINEL] && is_op_char(lexer->lookahead) &&
      lexer->lookahead != '/') {
    char op[4] = {0};
    int op_len = 0;
    do {
      if (op_len < 3) {
        op[op_len] = (char)lexer->lookahead;
      }
      op_len++;
      advance(lexer);
    } while (is_op_char(lexer->lookahead) && lexer->lookahead != '/');
    if (lexer->lookahead == '/') {
      return false;
    }
    lexer->mark_end(lexer);
    // Reserved sequences are never names (`enum = 2`, `{ enum => 1 }`).
    static const char *const reserved[] = {
        "=", "#", "@", "=>", "<-", "<:", ">:", "<%", "?=>", "=>>", ":"};
    if (op_len <= 3 &&
        word_in(op, reserved, sizeof(reserved) / sizeof(reserved[0]))) {
      return false;
    }
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      advance(lexer);
    }
    int32_t c = lexer->lookahead;
    bool header = c == '[' || c == '{' || c == ':' || c == '(' ||
                  c == '\n' || c == '\r' || lexer->eof(lexer);
    if (!header && c >= 'a' && c <= 'z') {
      static const char *const clause[] = {"extends", "derives"};
      char next[sizeof "extends"];
      int len = read_word(lexer, next, (int)sizeof next, NULL);
      header = len > 0 &&
               word_in(next, clause, sizeof(clause) / sizeof(clause[0]));
    }
    if (!header) {
      return false;
    }
    lexer->result_symbol = OP_NAME;
    return true;
  }

  // A symbolic operator in postfix position is lexed here, as is the
  // fewer-braces colon. An operator that continues its expression, on the
  // same line or over a line break, stays with the internal per-class
  // tokens: since the postfix reading only exists through this branch, the
  // internal tokens admit no statement split after `left op`.
  // COLON_EOL only ever lexes a lone `:`, so that leg needs a colon first.
  // The branch also carries every operator containing `/`, which the
  // internal tokens cannot express, so an operator class or a `/` alone
  // opens it too.
  if (!valid_symbols[ERROR_SENTINEL] &&
      (is_op_char(lexer->lookahead) || lexer->lookahead == '/') &&
      ((valid_symbols[COLON_EOL] && lexer->lookahead == ':') ||
       valid_symbols[POSTFIX_OP] || valid_symbols[POSTFIX_STAR] ||
       valid_symbols[op_left_class(lexer->lookahead)] ||
       valid_symbols[OP_NAME])) {
    // Collect the operator's non-slash characters. Only the first 3 chars
    // are kept, since anything longer cannot be one of the reserved
    // sequences checked below. A leading `/` is not collected: every slash
    // goes through the runner below, which decides by the next character
    // whether it opens a comment.
    char op[4] = {0};
    int op_len = 0;
    while (is_op_char(lexer->lookahead)) {
      if (op_len < 3) {
        op[op_len] = (char)lexer->lookahead;
      }
      op_len++;
      advance(lexer);
    }
    lexer->mark_end(lexer);
    // Whether a comment cut the operator's `/`-run short.
    bool stopped_at_comment = false;
    // Whether the `/`-run consumed any characters: a `*`-led operator
    // whose run took a `/` is not the lone `*` of a vararg splice.
    bool slash_run = false;
    // The last two characters the run accepted: the class of a
    // comment-stopped operator is read from them (`:` right, `=` assign).
    int32_t last_op_char = 0;
    int32_t second_op_char = 0;
    // Total operator length: op_len only counts the run before the first
    // `/` (slashes go through the runner), so `+?/!=` would look like a
    // two-character `!=` comparison to op_stopped_class without this.
    int total_op_len = op_len;
    // Whether the operator's last accepted character is a `/`.
    bool ends_in_slash = false;
    // A `/` next carries the operator on, so the colon is not a lone one —
    // unless that `/` opens a comment (`x:/*note*/ Int => b`), which leaves
    // the colon lone. A `/` that continues the operator is marked here so
    // the runner below keeps it in the token.
    bool colon_slash = false;
    bool lone_colon = op_len == 1 && op[0] == ':';
    bool line_blank = false;
    // Whether line_blank already holds the rest-of-line verdict — the
    // check consumes input, so it must never run twice.
    bool rest_checked = false;
    // These sequences are not infix operators, so the line does not
    // continue. They mirror the grammar's reserved string tokens. Entries
    // must stay at most 3 characters, or op[] above must grow. The
    // first-character gate at each use skips the scan for common operators.
    static const char *const reserved[] = {
        "=", "#", "@", "=>", "<-", "<:", ">:", "<%", "?=>", "=>>"};

    if (lone_colon && lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '/' || lexer->lookahead == '*') {
        // `:` + comment: still a lone colon, and the first `/` is already
        // consumed — the line-end check must start inside the comment
        // (the consumed characters are re-lexed as the comment opener, so
        // reading ahead here costs nothing). A line comment means blank;
        // a block comment decides by where it ends and what follows.
        if (lexer->lookahead == '/') {
          while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
            advance(lexer);
          }
          line_blank = true;
        } else {
          advance(lexer);
          bool comment_newline = false;
          consume_block_comment_body_ex(lexer, false, &comment_newline);
          /* A newline inside the comment ends the colon's line — but only
             where the fewer-braces colon is on the table. Inside braces
             there is no indentation syntax, so the comment stays
             transparent and a braced typed lambda still reads its param. */
          line_blank =
              (valid_symbols[COLON_EOL] && comment_newline) ||
              rest_of_line_is_blank_or_comments(lexer);
          rest_checked = true;
        }
      } else {
        lexer->mark_end(lexer);
        colon_slash = true;
        lone_colon = false;
      }
    }
    if (lone_colon) {
      // A lone `:` ending its line is the fewer-braces colon (scalac's
      // COLONeol), as is one before a lambda head that ends its line.
      // Deciding it at the token level kills the cross-newline
      // ascription fork that GLR would otherwise keep alive across the region.
      bool blank =
          line_blank ||
          (!rest_checked && rest_of_line_is_blank_or_comments(lexer));
      // An empty indented body needs an end marker after it. Only the new
      // token takes the grammar's empty-body alternative; when the next
      // significant line does not start one, the colon keeps its usual
      // reading. `blank` is required first so this probe never advances
      // past content the checks below still need to see.
      if (blank && valid_symbols[EMPTY_BODY_COLON] &&
          empty_body_end_follows(lexer)) {
        lexer->result_symbol = EMPTY_BODY_COLON;
        return true;
      }
      if (valid_symbols[COLON_MID] && !blank) {
        lexer->result_symbol = COLON_MID;
        return true;
      }
      if (valid_symbols[COLON_EOL] &&
          (blank || colon_lambda_follows(lexer, prev_width))) {
        lexer->result_symbol = COLON_EOL;
        return true;
      }
      return false;
    }
    // An operator may end in `/` when that `/` does not open a comment. A
    // regex cannot see the character after it, so this is the only reading,
    // and the first character alone fixes the SLS 6.12.3 precedence class.
    // `#!` opens a script header, whose path is not part of an operator.
    bool shebang = op_len >= 2 && op[0] == '#' && op[1] == '!';
    enum TokenType op_class =
        op_left_class(op_len ? op[0] : lexer->lookahead);
    // The runner also has to see a bare `//` or `/*` here even when no
    // operator-class token is valid: a `/` that opens a comment must stop
    // the scan before the postfix logic below can claim it as an operator.
    if ((lexer->lookahead == '/' || colon_slash) && !shebang) {
      // One step per OP_STEP in grammar.js. A `/` is taken only when what
      // follows it cannot open a comment, so the token never needs to give
      // characters back. The end is marked per accepted character, so a
      // comment still bounds the token where it started.
      bool at_comment = false;
      // Whether the run consumed any operator character before a comment.
      // A bare `//` or `/*` here is a comment opener, not an operator: the
      // first `/` belongs to the comment, so the internal tokens must win.
      bool run_marked = false;
      if (colon_slash) {
        // The lone-colon check already took a `/` that continues the
        // operator (`:/=`); the run starts after it with the `/` counted.
        run_marked = true;
        slash_run = true;
        ends_in_slash = true;
        last_op_char = '/';
      }
      while (!at_comment) {
        int32_t c = lexer->lookahead;
        if (c == '/') {
          advance(lexer);
          at_comment = lexer->lookahead == '/' || lexer->lookahead == '*';
        } else if (is_op_char(c)) {
          advance(lexer);
        } else {
          break;
        }
        if (!at_comment) {
          ends_in_slash = c == '/';
          lexer->mark_end(lexer);
          run_marked = true;
          slash_run = true;
          second_op_char = last_op_char;
          last_op_char = c;
          total_op_len++;
        }
      }
      // A Unicode opchar would carry the operator past what this reads, so
      // hand the whole token back to the internal lexer. A `/`-tail ends the
      // infix reading when nothing but a close, a separator, a comment or
      // the line end follows — the postfix checks below decide that case
      // (`(x /:/)`). An operand on the same line keeps the class token, the
      // only spelling an operator ending in `/` has.
      // A non-ASCII char is either an opchar carrying the operator past
      // what this reads or a letter operand (`10/π`) — the internal
      // lexer's real char classes decide which.
      if (ends_in_slash && lexer->lookahead >= 0x80) {
        return false;
      }
      if (ends_in_slash && lexer->lookahead < 0x80) {
        bool operand_follows = false;
        // Line breaks seen so far. A single line break continues the
        // expression (SLS 1.2: `x /\n y` is the `/` infix); a blank line
        // (two breaks) separates statements, so a word like `export` after it
        // is a new declaration, not this operator's operand. A CRLF pair
        // counts once.
        int line_breaks = 0;
        for (;;) {
          advance_past_blanks(lexer);
          int32_t c = lexer->lookahead;
          // A line ending in an operator continues on the next line (SLS
          // 1.2): `x /\n y` is still the `/` infix. A blank line (two
          // breaks) separates statements instead, so the failsafe `export`
          // operand read below does not cross it.
          if (c == '\n' || c == '\r') {
            advance(lexer);
            if (c == '\r' && lexer->lookahead == '\n') {
              advance(lexer);
            }
            if (++line_breaks >= 2) {
              // Inside brackets the blank is transparent: an unmatched
              // close ahead keeps the infix reading. A separated statement
              // never continues the `/`, so a failed walk ends the probe
              // here with postfix: the shortened walk leaves the lexer just
              // past the next statement's first word, which the line-end
              // reads below would mistake for this operator's operand.
              if (blank_nested_operand(lexer, scanner)) {
                operand_follows = true;
                scanner->nested_ready = 0;
                break;
              }
              scanner->nested_ready = 0;
              if (!valid_symbols[POSTFIX_OP]) {
                if (emit_op_class(lexer, valid_symbols, op_class)) {
                  return true;
                }
                return false;
              }
              if ((op[0] == '=' || op[0] == '<' || op[0] == '>' ||
                   op[0] == '#' || op[0] == '@' || op[0] == '?') &&
                  op_len <= 3 &&
                  word_in(op, reserved,
                          sizeof(reserved) / sizeof(reserved[0]))) {
                return false;
              }
              lexer->result_symbol = POSTFIX_OP;
              return true;
            }
            continue;
          }
          if (lexer->eof(lexer) || is_close_or_separator(c)) {
            break;
          }
          if (c == '@') {
            // An annotation starts a declaration, never an operand:
            // `x /` followed by `@deprecated val y` is a postfix `/`
            // before that definition, comment or not.
            break;
          }
          if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')) {
             char kw[sizeof "protected"];
            int kw_len = read_word(lexer, kw, (int)sizeof kw, NULL);
            // A definition keyword cannot be the operand: `x /\nval v` is
            // a postfix `/` before `val`, not `x / val`. This mirrors the
            // definition_words check on the postfix path; `enum` stays out
            // for the same reason (it can be the operand identifier), and
            // `case` is added since a `case` clause is never an operand.
            static const char *const decls[] = {
                "abstract", "case",      "class",   "def",
                "final",    "given",     "import",  "implicit", "lazy",
                "object",   "override",  "package", "private",
                "protected", "sealed",   "trait",   "type",  "val",
                "var",
            };
            if (kw_len > 0 && word_in(kw, decls,
                                      sizeof(decls) / sizeof(decls[0]))) {
              break;
            }
            // `export` is also a plain Scala 2 identifier (`10 / export`
            // is division), so the word alone cannot decide: a following
            // path or a standalone `=` makes it a declaration. The shared
            // probe skips comments the same way the parser does, so
            // `export /* facade */ delegate.value` is a declaration too.
            if (kw_len == 6 && memcmp(kw, "export", 6) == 0 &&
                soft_keyword_starts_declaration(lexer)) {
              break;
            }
            // `enum` is both a soft identifier and a definition starter,
            // so the word alone cannot decide either: peek at the token
            // after it the way the postfix path does. An identifier start
            // (`enum Foo`) or `=` (a variable named `enum`) opens a
            // definition; anything else keeps the operand read. A tail
            // keyword continues the operand instead (`10 / enum match {…}`
            // divides before matching), the way the `export` probe above
            // reads it.
            if (kw_len == 4 && memcmp(kw, "enum", 4) == 0) {
              int32_t after = peek_past_blanks_comments(lexer);
              bool name_head = (after >= 'a' && after <= 'z') ||
                               (after >= 'A' && after <= 'Z') ||
                               after == '_' || after == '$' || after == '=';
              if (name_head &&
                  !(is_alpha(after) && word_is_expression_tail(lexer))) {
                break;
              }
            }
          }
          if (c != '/') {
            operand_follows = true;
            break;
          }
          advance(lexer);
          if (lexer->lookahead == '/') {
            // A line comment is transparent: the operand can arrive on the
            // next line (`x +/ // note\n  y` is one infix expression), so the
            // probe continues past the comment instead of declaring the
            // operator postfix.
            while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
              advance(lexer);
            }
            continue;
          }
          if (lexer->lookahead != '*') {
            operand_follows = true;  // a lone '/' is operand text
            break;
          }
          advance(lexer);
          consume_block_comment_body(lexer);
        }
        if (operand_follows) {
          lexer->result_symbol = valid_symbols[op_class] ? op_class : OP_NAME;
          return true;
        }
        // The mark still ends the operator at its `/`; the reads above are
        // re-lexed for the comment or close that follows.
      }
      if (!at_comment && !ends_in_slash) {
        return false;
      }
      // Nothing operator-like preceded the comment opener (`x +//c` or a
      // bare `//`/`/*`): the internal lexer's operator run stops before the
      // same `/` and its comment rules take over — nothing to emit here.
      // The exception is a bare `/*` with no operator collected: `//` has an
      // internal token, but BLOCK_COMMENT is external and the mid-line check
      // below this branch is unreachable while the postfix path can claim
      // the `/`, so emit it right here.
      if (!run_marked) {
        if (op_len == 0 && lexer->lookahead == '*' &&
            valid_symbols[BLOCK_COMMENT]) {
          advance(lexer);
          return lex_block_comment(lexer);
        }
        return false;
      }
      // The lookahead sits on the comment's second character. Comments are
      // transparent, so finish this one and let the checks below read what
      // follows — an operand can still arrive on the next line
      // (`x /+ // c\n  y`), while a comment-only tail is postfix.
      if (lexer->lookahead == '/') {
        while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
          advance(lexer);
        }
      } else {
        advance(lexer);
        consume_block_comment_body(lexer);
      }
      stopped_at_comment = true;
    }
    // The branch is also entered for COLON_EOL-only states. Everything from
    // here on emits a postfix token, so bail out early where none is valid.
    // A comment-stopped operator's class is read from its last accepted
    // character: the internal class tokens cannot spell it (the internal
    // run would absorb the comment's `/`), so the right-associative
    // `:`-tail and the `=` assignment go out through the OP_RIGHT_* and
    // OP_ASSIGN externals.
    enum TokenType postfix_sym =
        (op_len == 1 && op[0] == '*' && !slash_run) ? POSTFIX_STAR
                                                  : POSTFIX_OP;
    if (!valid_symbols[postfix_sym]) {
      if (stopped_at_comment || ends_in_slash) {
        enum TokenType cls =
            ends_in_slash
                ? op_class
                : op_stopped_class(op_len ? op[0] : '/', last_op_char,
                                   second_op_char, total_op_len);
        if (emit_op_class(lexer, valid_symbols, cls)) {
          return true;
        }
      }
      return false;
    }
    // These sequences are not infix operators, so the line does not
    // continue. They mirror the grammar's reserved string tokens. Entries
    // must stay at most 3 characters, or op[] above must grow. The
    // first-character gate skips the scan for the common operators.
    if (op[0] == '=' || op[0] == '<' || op[0] == '>' || op[0] == '#' ||
        op[0] == '@' || op[0] == '?') {
      if (op_len <= 3 &&
          word_in(op, reserved, sizeof(reserved) / sizeof(reserved[0]))) {
        return false;
      }
    }
    // A trailing comment counts as the line end because scalac treats it as
    // transparent, so `p || // c` still continues on the next line.
    if (!rest_of_line_is_blank_or_comments(lexer)) {
      // Mid-line, the call left the lookahead at the next real character (or
      // just past a lone `/`). An operator directly before a closing
      // delimiter or a list separator is postfix: the vararg splice `f(xs*)`
      // or `(p | q.r +) ^^ t`. The external token makes the whole
      // lower-precedence chain reduce first, which the per-class infix
      // tokens would not allow.
      if (is_close_or_separator(lexer->lookahead)) {
        lexer->result_symbol = postfix_sym;
        return true;
      }
      // The assignment `=` starts no expression either, so the operator is
      // the postfix one an update calls (`v<1> = 10`). The end is marked,
      // so reading past it to rule out `=>` and `==` is free.
      if (lexer->lookahead == '=') {
        advance(lexer);
        if (!is_op_char(lexer->lookahead)) {
          lexer->result_symbol = postfix_sym;
          return true;
        }
      }
      // An operand follows on the same line (`x /+/*c*/ y`), so the run is
      // infix. A comment-stopped or `/`-tailed operator has no internal
      // spelling (the internal run would absorb the comment's `/`), so its
      // class goes out here.
      if (stopped_at_comment || ends_in_slash) {
        enum TokenType cls =
            ends_in_slash
                ? op_class
                : op_stopped_class(op_len ? op[0] : '/', last_op_char,
                                   second_op_char, total_op_len);
        if (emit_op_class(lexer, valid_symbols, cls)) {
          return true;
        }
      }
      return false;
    }
    // The right operand must be able to start an expression. Comments and line
    // breaks before it are transparent. A comment-only tail to EOF is postfix.
    if (!has_operand(lexer, scanner)) {
      lexer->result_symbol = postfix_sym;
      return true;
    }
    if (scanner->nested_ready) {
      // The blank sat inside brackets: skip the new-statement checks,
      // whose reads the nesting proof already consumed, and continue
      // the infix reading below.
      scanner->nested_ready = 0;
    } else {
    // A `.` or a `=` next also ends the infix reading, but those lines read
     // best with the internal tokens, as before.
    if (lexer->lookahead == '.' || lexer->lookahead == '=') {
      return false;
    }
    // No expression starts with `@` either. The next line is an annotated
    // definition, so the operator was postfix (`x --?` + `@deprecated val
    // y = 1`).
    if (lexer->lookahead == '@') {
      lexer->result_symbol = postfix_sym;
      return true;
    }
    // A next line starting with a definition or modifier keyword begins a new
    // statement, so the operator was postfix (`x --?` + `val y = ...`, Scala 2
    // postfixOps).
    if (lexer->lookahead >= 'a' && lexer->lookahead <= 'z') {
      // Hard keywords that can only begin a definition. Soft modifiers
      // (`inline`, `open`, `opaque`, `transparent`, `infix`) stay out: they
      // are ordinary identifiers, so such a line can be the right operand.
      static const char *const definition_words[] = {
          "abstract", "class", "def",    "final",
          "import",   "implicit", "lazy",   "object", "override",
          "package",  "private", "protected", "sealed", "trait", "type",
          "val",      "var",
      };
      // Sized for the longest word above. read_word reports a longer or
      // non-ASCII identifier as -1, which correctly skips the check.
      char word[sizeof "protected"];
      int len = read_word(lexer, word, (int)sizeof word, NULL);
      if (len > 0 &&
          word_in(word, definition_words,
                  sizeof(definition_words) / sizeof(definition_words[0]))) {
        lexer->result_symbol = postfix_sym;
        return true;
      }
      // `enum` is both a soft identifier and a definition starter, so the
      // word alone cannot pick a side: `x --?` + `enum Foo {}` is a new
      // statement (postfix), while `1 +` + `enum` continues the expression.
      // Peek at the token after `enum`: an identifier start (`enum Foo`)
      // is an enum definition, `=` is a standalone assignment to a variable
      // named `enum` (`enum = 1`); every other token — `(enum(2)` calls
      // the function `enum`, an enum declaration needs a name first), `)`,
      // `,`, `.`, `:`, an operator or end-of-line — means the word is the
      // right operand. A tail keyword continues the operand instead
      // (`1 +` + `enum match {…}` matches on `enum`), the way the `given`
      // probe below reads it.
      if (len == 4 && strcmp(word, "enum") == 0) {
        int32_t c = peek_past_blanks_comments(lexer);
        bool name_head = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
                         c == '_' || c == '$' || c == '=';
        if (name_head && !(is_alpha(c) && word_is_expression_tail(lexer))) {
          lexer->result_symbol = postfix_sym;
          return true;
        }
      }
      // `export` shares `enum`'s ambiguity: it is a hard keyword in Scala 3
      // but a plain identifier in Scala 2, so `1 +` + `export` is division
      // while `x --?` + `export a.b` / `export = 1` is a new statement.
      // The shared probe skips comments the same way the parser does, so a
      // commented, back-quoted or non-ASCII path counts too. `export {…}`
      // stays an operand (call with a brace block).
      if (len == 6 && strcmp(word, "export") == 0 &&
          soft_keyword_starts_declaration(lexer)) {
        lexer->result_symbol = postfix_sym;
        return true;
      }
      // `given` gets the same split as `enum`: a definition follows a type or
      // parameter name (`given Foo`), a type-parameter list (`given [T] =>`),
      // or a using clause (`given (using Ord[T]) =>`), while `given(`,
      // `given.`, `given:` and the like are an expression operand (`x +` +
      // `given(1)` calls the function `given`). `=` names a variable being
      // assigned.
      if (len == 5 && strcmp(word, "given") == 0) {
        int32_t c = peek_past_blanks_comments(lexer);
        if (is_alpha(c) || c == '_' || c == '$' || c == '`' ||
            nonascii_id_start(c)) {
          // A keyword that continues the expression (`x +` + `given match
          // {…}` matches on the call result) cannot also name the given,
          // and neither can an interpolator (`given s"..."` passes the
          // string to `given`).
          if (!(is_alpha(c) &&
                (word_is_expression_tail(lexer) || name_is_interpolator(lexer)))) {
            lexer->result_symbol = postfix_sym;
            return true;
          }
        } else if (c >= '0' && c <= '9') {
          // `given 42 = …` is an anonymous given of singleton literal
          // type; a digit can never continue the operand expression.
          lexer->result_symbol = postfix_sym;
          return true;
        } else if (c == '=') {
          // A lone `=` assigns the variable (`given = 1`); `=` continuing
          // into an operator is infix (`given == y` compares).
          advance(lexer);
          if (!is_op_char(lexer->lookahead)) {
            lexer->result_symbol = postfix_sym;
            return true;
          }
        }
        // `[` is ambiguous: `given [T] => …` is a definition's type
        // parameter list, but `given[Int](1)` calls a function `given`
        // with explicit type arguments. Skip the balanced brackets and
        // look at what follows: `=>`/`:`/`extends`/`with` or a name is a
        // definition, call parens and operand punctuation mean the
        // expression read.
        if (c == '[') {
          int depth = 1;
          int32_t prev = '[';
          advance(lexer);
          while (!lexer->eof(lexer) && depth > 0) {
            if (lexer->lookahead == '[') {
              depth++;
              advance(lexer);
              prev = '[';
            } else if (lexer->lookahead == ']') {
              depth--;
              advance(lexer);
              prev = ']';
            } else {
              skip_group_char(lexer, &prev);
            }
          }
          if (depth == 0) {
            c = peek_past_blanks_comments(lexer);
            if (is_alpha(c)) {
              // `given[Int] match {…}` matches on the call result — a tail
              // keyword never starts the given's name or result type.
              if (!word_is_expression_tail(lexer)) {
                lexer->result_symbol = postfix_sym;
                return true;
              }
            } else if (c == '_' || c == ':' || c == '`' ||
                       nonascii_id_start(c)) {
              lexer->result_symbol = postfix_sym;
              return true;
            } else if (c == '=') {
              advance(lexer);
              if (lexer->lookahead == '>') {
                lexer->result_symbol = postfix_sym;
                return true;
              }
            }
          }
        }
        // `(using …)` opens a using clause — after `given` directly or
        // after its type parameter list — but `given(using = 2)` calls
        // `given` with the named argument `using`. A balanced parenthesized
        // group followed by `=`/`with`/`extends` is an anonymous given of
        // tuple or function type (`given (Int, Int) = …`); anything else is
        // a call's argument list.
        if (c == '(') {
          advance(lexer);
          c = peek_past_blanks_comments(lexer);
          int32_t inner_last = c;
          // A `:` after the group opens the given's result type only when
          // the group holds an actual using clause — `using` followed by
          // a parenthesized type (`using (Int, Int)`). A bare `using`
          // (`given(using)`), a named argument (`given(using = 2)`), or a
          // call through `using` (`given(using(1))`) is an ordinary
          // argument, so a `:` after the group ascribes the call instead.
          bool using_clause = false;
          bool using_head = false;
          bool inner_open = false;
          if (c >= 'a' && c <= 'z') {
            char inner[sizeof "using"];
            int inner_len =
                read_word(lexer, inner, (int)sizeof inner, NULL);
            if (inner_len > 0) {
              inner_last = inner[inner_len - 1];
            }
            using_head = inner_len == 5 && strcmp(inner, "using") == 0;
            // `using` opens a clause when a type follows it: a name
            // (`using Ord[T]`) or a literal singleton type (`using 42`,
            // `using "lit"`). A parenthesized group runs through the
            // balanced scan below: the first token inside tells a type
            // (`using (Int, Int)`) from a call's argument (`using(1)`),
            // and the definition syntax after the group decides the rest.
            // `given(using)` passes the Scala 2 value `using` as an
            // ordinary argument, and `given(using = 2)` is a named
            // argument. Both keep the call's operand read.
            int32_t after_using = peek_past_blanks_comments(lexer);
            if (using_head &&
                (is_alpha(after_using) || after_using == '_' ||
                 after_using == '$' || after_using == '`' ||
                 after_using == '"' ||
                 (after_using >= '0' && after_using <= '9') ||
                 nonascii_id_start(after_using))) {
              lexer->result_symbol = postfix_sym;
              return true;
            }
            // Only a parenthesized group after `using` still needs the
            // balanced scan below, and only a parenthesized type proves a
            // clause: the first token inside decides. A value head — a
            // literal, a lowercase name, a wildcard, or an empty list —
            // proves the Scala 2 call `using(...)`, so the `:` check below
            // must not read a declaration. Anything else (`using (Int,
            // Int)`) keeps the clause read.
            if (using_head && after_using == '(') {
              advance(lexer);
              int32_t head = peek_past_blanks_comments(lexer);
              using_clause =
                  !((head >= '0' && head <= '9') || head == '"' ||
                    head == '\'' || head == '_' || head == ')' ||
                    (head >= 'a' && head <= 'z'));
              inner_open = true;
            }
          }
          // `prev` is the last consumed character: the using-check above
          // may already have read a word, so the interpolator detection in
          // skip_group_char needs the real predecessor of the first
          // unscanned character, not the group's opening paren. Stepping
          // into the inner group leaves its paren behind instead, one
          // depth deeper.
          int32_t prev = inner_open ? '(' : inner_last;
          int pdepth = inner_open ? 2 : 1;
          while (!lexer->eof(lexer) && pdepth > 0) {
            if (lexer->lookahead == '(') {
              pdepth++;
              advance(lexer);
              prev = '(';
            } else if (lexer->lookahead == ')') {
              pdepth--;
              advance(lexer);
              prev = ')';
            } else {
              skip_group_char(lexer, &prev);
            }
          }
          if (pdepth == 0) {
            int32_t f = peek_past_blanks_comments(lexer);
            // A lone `=` opens an anonymous given of tuple or function
            // type; `=` continuing into an operator stays infix
            // (`given(2) == 3` compares). A `:` after a group holding an
            // actual using clause opens the given's result type (`given
            // (using (Int, Int)): String = ...`); after any other group —
            // including a bare `using` argument (`given(using): T`) or a
            // call through `using` (`given(using(1)): T`) — it is the
            // call's type ascription, not a declaration marker, so it
            // keeps the operand read.
            if (using_clause && f == ':') {
              lexer->result_symbol = postfix_sym;
              return true;
            }
            if (f == '=') {
              advance(lexer);
              // `=>` opens a conditional given's result (`given (x: T) =>
              // body`); a bare `=` opens an anonymous given of tuple or
              // function type. `==` and other operator runs stay infix.
              if (lexer->lookahead == '>' || !is_op_char(lexer->lookahead)) {
                lexer->result_symbol = postfix_sym;
                return true;
              }
            }
            if (f == 'w' || f == 'e') {
              char tail[sizeof "extends"];
              int tail_len =
                  read_word(lexer, tail, (int)sizeof tail, NULL);
              if ((tail_len == 4 && strcmp(tail, "with") == 0) ||
                  (tail_len == 7 && strcmp(tail, "extends") == 0)) {
                lexer->result_symbol = postfix_sym;
                return true;
              }
            }
          }
        }
      }
    }
    }
    // Any other operand continues the expression, on this line or over the
    // break; the internal per-class token carries the operator's precedence.
    // A comment-stopped or `/`-tailed run has no internal spelling, so the
    // class or name token goes out here instead.
    if (stopped_at_comment || ends_in_slash) {
      enum TokenType cls =
          ends_in_slash
              ? op_class
              : op_stopped_class(op_len ? op[0] : '/', last_op_char,
                                 second_op_char, total_op_len);
      if (emit_op_class(lexer, valid_symbols, cls)) {
        return true;
      }
    }
    return false;
  }

  // Mid-line block comments with no layout decision pending. `/*` is plain
  // text where SUPPRESS_BLOCK_COMMENT or a string-content state is valid.
  // In error recovery all symbols look valid and lexing the comment is safe.
  if (valid_symbols[BLOCK_COMMENT] && lexer->lookahead == '/' &&
      (valid_symbols[ERROR_SENTINEL] ||
       !(valid_symbols[SUPPRESS_BLOCK_COMMENT] ||
         valid_symbols[SIMPLE_STRING_MIDDLE] ||
         valid_symbols[INTERPOLATED_STRING_MIDDLE] ||
         valid_symbols[RAW_STRING_MIDDLE] ||
         valid_symbols[RAW_STRING_MULTILINE_MIDDLE] ||
         valid_symbols[INTERPOLATED_MULTILINE_STRING_MIDDLE] ||
         valid_symbols[MULTILINE_STRING_END]))) {
    advance(lexer);
    if (lexer->lookahead == '*') {
      advance(lexer);
      return lex_block_comment(lexer);
    }
    // A lone '/' or a line comment. Nothing else external can match here.
    return false;
  }

  if (valid_symbols[SIMPLE_STRING_START] && lexer->lookahead == '"') {
    advance(lexer);
    lexer->mark_end(lexer);

    if (lexer->lookahead == '"') {
      advance(lexer);
      if (lexer->lookahead == '"') {
        advance(lexer);
        lexer->result_symbol = SIMPLE_MULTILINE_STRING_START;
        lexer->mark_end(lexer);
        return true;
      }
    }

    lexer->result_symbol = SIMPLE_STRING_START;
    return true;
  }

  // We need two tokens of lookahead to determine if we are parsing a raw string,
  // the `raw` and the `"`, which is why we need to do it in the external scanner.
  if (valid_symbols[RAW_STRING_START] && lexer->lookahead == 'r') {
    advance(lexer);
    if (lexer->lookahead == 'a') {
      advance(lexer);
      if (lexer->lookahead == 'w') {
        advance(lexer);
        if (lexer->lookahead == '"') {
          lexer->mark_end(lexer);
          lexer->result_symbol = RAW_STRING_START;
          return true;
        }
      }
    }
  }

  if (valid_symbols[SIMPLE_STRING_MIDDLE]) {
    return scan_string_content(lexer, false, STRING_MODE_SIMPLE);
  }

  if (valid_symbols[INTERPOLATED_STRING_MIDDLE]) {
    return scan_string_content(lexer, false, STRING_MODE_INTERPOLATED);
  }

  if (valid_symbols[RAW_STRING_MIDDLE]) {
    return scan_string_content(lexer, false, STRING_MODE_RAW);
  }

  if (valid_symbols[RAW_STRING_MULTILINE_MIDDLE]) {
    return scan_string_content(lexer, true, STRING_MODE_RAW);
  }  

  if (valid_symbols[INTERPOLATED_MULTILINE_STRING_MIDDLE]) {
    return scan_string_content(lexer, true, STRING_MODE_INTERPOLATED);
  }

  // We still need to handle the simple multiline string case, but there is
  // no `MULTILINE_STRING_MIDDLE` token, and `MULTILINE_STRING_END` is used
  // by all three of simple raw, and interpolated multiline strings. So this 
  // check needs to come after the `INTERPOLATED_MULTILINE_STRING_MIDDLE` and
  // `RAW_STRING_MULTILINE_MIDDLE` check, so that we can be sure we are in a 
  // simple multiline string context.
  if (valid_symbols[MULTILINE_STRING_END]) {
    return scan_string_content(lexer, true, STRING_MODE_SIMPLE);
  }

  // Scala 3 lets a `match`/`catch`'s `case` clauses align with the enclosing
  // region instead of indenting deeper. Open a flagged region so the OUTDENT
  // logic above closes it on a same-width non-case line. Only states after
  // `match`/`catch` or a case `=>` reach here, so no new grammar production is
  // needed. Returning false is safe because lookahead 'c' lets no other external
  // token fire.
  if (valid_symbols[INDENT] && !valid_symbols[ERROR_SENTINEL] &&
      newline_count > 0 && lexer->lookahead == 'c' &&
      prev != -1 && indentation_size == prev_width) {
    lexer->mark_end(lexer);
    if (is_case_clause_intro(lexer)) {
      array_push(&scanner->indents,
                 (int16_t)(indentation_size | CASE_INDENT_FLAG));
      lexer->result_symbol = INDENT;
      LOG("    INDENT (same-width case region)\n");
      return true;
    }
    // The word was not `case`. A `catch` at this width belongs to an
    // enclosing try. The `case` probe above stopped at its `t`, so the
    // remainder is `tch` (zero width: mark_end ran above).
    if (valid_symbols[CONTROL_TAIL_GATE] && scan_word(lexer, "tch")) {
      lexer->result_symbol = CONTROL_TAIL_GATE;
      return true;
    }
    return false;
  }

  // Zero-width gate before a control-tail keyword (see _control_tail_gate in
  // the grammar). Tails on the same line, and tails the semicolon machinery
  // never sees (inside parentheses, or after an emitted semicolon slot),
  // arrive here.
  //
  // An alphanumeric operator that ends its line shares the word read: it
  // continues the expression when the next line starts an operand, as a
  // symbolic one does. scalac's infixOps skips one line break after any
  // operator name when the next token can start an operand
  // (newLineOptWhenFollowing). Only the infix production takes this token,
  // so `a getOrElse` + `b` stays one expression instead of a postfix call
  // and a new statement. Everything else declines, and the internal word
  // token reads the name as before.
  bool gate = valid_symbols[CONTROL_TAIL_GATE];
  // Emitting the token kills every GLR fork that reads the word as
  // something else, so it's only offered where no fork can:
  // - The name has blanks before it. In `!a`, the `a` is the operand of a
  //   prefix operator, though a fork may read `!` as the left operand.
  // - No operand can start here. In `if (c) foo`, a fork reads `foo` as
  //   the branch, which is right unless a `then` follows.
  // Right after `enum` the word is the definition's name (see NAME_GATE).
  bool word_op = valid_symbols[WORD_OPERATOR_EOL] && newline_count == 0 &&
                 indentation_size > 0 && !valid_symbols[SIMPLE_STRING_START] &&
                 !valid_symbols[NAME_GATE];
  if ((gate || word_op) && !valid_symbols[ERROR_SENTINEL] &&
      (is_word_start(lexer->lookahead) || lexer->lookahead == '`')) {
    lexer->mark_end(lexer);
    if (lexer->lookahead == '`') {
      if (!word_op) {
        return false;
      }
      advance(lexer);
      while (lexer->lookahead != '`') {
        if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
            lexer->lookahead == '\r') {
          return false;
        }
        advance(lexer);
      }
      advance(lexer);
    } else {
      char word[sizeof "protected"];
      bool underscore_tail = false;
      int len = read_word(lexer, word, (int)sizeof word, &underscore_tail);
      // `do` and `while` stay ungated: they can start a statement, and
      // gate validity blends in from unrelated GLR forks.
      static const char *const tail_words[] = {
          "catch", "else", "finally", "then", "yield"};
      if (len > 0 && word_in(word, tail_words,
                             sizeof(tail_words) / sizeof(tail_words[0]))) {
        if (gate) {
          lexer->result_symbol = CONTROL_TAIL_GATE;
          return true;
        }
        return false;
      }
      if (!word_op) {
        return false;
      }
      // Keywords never name an operator. `derives` and `end` are soft, but
      // after an operand they only ever start a clause.
      static const char *const keywords[] = {
          "abstract", "case",     "catch",   "class",   "def",     "derives",
          "do",       "else",     "end",     "enum",    "export",  "extends",
          "false",    "final",    "finally", "for",     "forSome", "given",
          "if",       "implicit", "import",  "lazy",    "macro",   "match",
          "new",      "null",     "object",  "override", "package", "private",
          "protected", "return",  "sealed",  "super",   "then",    "this",
          "throw",    "trait",    "true",    "try",     "type",    "val",
          "var",      "while",    "with",    "yield",
      };
      // A lone `_` is a placeholder or an eta-expansion, not a name.
      if (len > 0 &&
          (word_in(word, keywords, sizeof(keywords) / sizeof(keywords[0])) ||
           strcmp(word, "_") == 0)) {
        return false;
      }
      // An operator suffix after a final `_` belongs to the name: `unary_!`.
      if (underscore_tail) {
        while (is_op_char(lexer->lookahead)) {
          advance(lexer);
        }
      }
      // A non-ASCII letter carries the name on past what read_word takes.
      if (lexer->lookahead > 127) {
        return false;
      }
    }
    lexer->mark_end(lexer);
    // Only a comment may follow on the line. A block comment running onto
    // the next line is left to the internal tokens.
    if (!rest_of_line_is_blank_or_comments(lexer) ||
        (lexer->lookahead != '\n' && lexer->lookahead != '\r')) {
      return false;
    }
    if (lexer->lookahead == '\r') {
      advance(lexer);
    }
    if (lexer->lookahead == '\n') {
      advance(lexer);
    }
    int16_t width = 0;
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      advance(lexer);
      width++;
    }
    // A blank line ends the expression (scalac's NEWLINES), and so does a
    // line that closes the indentation region (scalac's OUTDENT).
    if (lexer->eof(lexer) || lexer->lookahead == '\n' ||
        lexer->lookahead == '\r' || width < prev_width) {
      return false;
    }
    if (!has_operand(lexer, scanner)) {
      return false;
    }
    if (scanner->nested_ready) {
      // The blank sat inside brackets: skip the new-statement checks,
      // whose reads the nesting proof already consumed, and continue
      // the leading infix reading below.
      scanner->nested_ready = 0;
    } else {
    if (lexer->lookahead == '.' ||
        lexer->lookahead == '=' || lexer->lookahead == '@') {
      return false;
    }
    // Words that start a definition or a clause can't start an operand.
    if (lexer->lookahead >= 'a' && lexer->lookahead <= 'z') {
      static const char *const not_operand[] = {
          "abstract", "case",   "catch",    "class",     "def",     "derives",
          "do",       "else",   "end",      "enum",      "export",  "extends",
          "final",    "finally", "forSome", "given",     "implicit", "import",
          "lazy",     "match",  "object",   "override",  "package", "private",
          "protected", "sealed", "then",    "trait",     "type",    "val",
          "var",      "with",   "yield",
      };
      char next[sizeof "protected"];
      int len = read_word(lexer, next, (int)sizeof next, NULL);
      if (len > 0 &&
          word_in(next, not_operand,
                  sizeof(not_operand) / sizeof(not_operand[0]))) {
        return false;
      }
    }
    }
    lexer->result_symbol = WORD_OPERATOR_EOL;
    LOG("    WORD_OPERATOR_EOL\n");
    return true;
  }

  return false;
}

//
