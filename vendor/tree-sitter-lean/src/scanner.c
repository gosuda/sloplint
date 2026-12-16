/*
 * External scanner for tree-sitter-lean.
 *
 * Externalized tokens:
 *   1. `_scanned_ident` — dotted, `«quoted»`, or Unicode identifiers.
 *      Plain ASCII single-component idents go through tree-sitter's
 *      internal lexer so word/keyword extraction works.
 *   2. Nested block/doc/module-doc comments.
 *   3. Raw string literals with matched `#`-delimiter counts.
 *   4. Layout-sensitive tokens `_indent`, `_dedent`, `_newline` that
 *      delimit tactic and do-block bodies.
 *
 * Lean's character classifications mirror `src/Init/Meta/Defs.lean`
 * upstream.
 */

#include "tree_sitter/parser.h"
#include "tree_sitter/alloc.h"
#include "tree_sitter/array.h"

#include <stdbool.h>
#include <stdint.h>
#include <string.h>

enum TokenType {
  SCANNED_IDENT,
  BLOCK_COMMENT,
  DOC_COMMENT,
  MODULE_DOC_COMMENT,
  RAW_STRING_LITERAL,
  INDENT,
  DEDENT,
  NEWLINE,
  NORM_OPEN,
  NORM_CLOSE,
  ERROR_SENTINEL,
  STRING_GAP,
};

#define NORM_BAR        0x2016 // ‖
#define SUBSCRIPT_PLUS  0x208a // ₊
#define SUBSCRIPT_E     0x2091

#define ID_BEGIN_ESCAPE 0x00ab // «
#define ID_END_ESCAPE   0x00bb // »

static inline bool is_alpha_ascii(int32_t c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

static inline bool is_digit_ascii(int32_t c) {
  return c >= '0' && c <= '9';
}

static bool is_letter_like(int32_t c) {
  return (0x3b1   <= c && c <= 0x3c9   && c != 0x3bb)
      || (0x391   <= c && c <= 0x3a9   && c != 0x3a0 && c != 0x3a3)
      || (0x3ca   <= c && c <= 0x3fb)
      || (0x1f00  <= c && c <= 0x1ffe)
      || (0x2100  <= c && c <= 0x214f)
      || (0x1d400 <= c && c <= 0x1d7ff)  /* Math alphanumeric symbols (𝟙, 𝒜, 𝔽, …) */
      || (0x00c0  <= c && c <= 0x00ff && c != 0x00d7 && c != 0x00f7)
      || (0x0100  <= c && c <= 0x017f);
}

static bool is_subscript_alnum(int32_t c) {
  return (0x2080 <= c && c <= 0x2089)
      || (0x2090 <= c && c <= 0x209c)
      || (0x1d62 <= c && c <= 0x1d6a)
      || c == 0x2c7c;
}

/* Superscripts are not id-rest upstream, but they can't start a
   notation/operator of their own — user notations like `ℝ³` or `xⁿ`
   otherwise split at the superscript and break the whole command.
   Identifying them keeps one name per atom; they are never
   id-first, so `x ²` can't produce this path. */
static bool is_superscript_alnum(int32_t c) {
  return c == 0x00b2 || c == 0x00b3 || c == 0x00b9
      || (0x2070 <= c && c <= 0x207f)
      || (0x1d2c <= c && c <= 0x1d61);
}

static bool is_id_first(int32_t c) {
  return is_alpha_ascii(c) || c == '_' || is_letter_like(c);
}

static bool is_id_rest(int32_t c) {
  return is_alpha_ascii(c)
      || is_digit_ascii(c)
      || c == '_' || c == '\'' || c == '!' || c == '?'
      || is_letter_like(c) || is_subscript_alnum(c)
      || is_superscript_alnum(c)
      /* Mathlib postfix-numeral atoms (`ℝ≥0`, `ℝ≥0∞`, `ℕ∞`, `ℤ≥0`):
         the postfix chars join the identifier instead of splitting
         into a fresh operator token. Side effect: unspaced `x≥0`
         scans as one identifier — linting only cares that it parses. */
      || c == 0x2265 || c == 0x2264 || c == '>' || c == '<'
      || c == 0x221e;
}

/*
 * Indent stack: each entry is the column (in columns, not bytes) of an
 * open tactic/do block. Always contains at least one entry — the base
 * (0). Tokens push and pop based on observed line indentation.
 */
struct Scanner {
  Array(uint16_t) indents;
  /* Columns where a block comment ended and where code follows it on the
     same line; zero when no comment-induced layout is pending. */
  struct CommentLayout { uint16_t end, code; } after_comment;
};

static inline void advance(TSLexer *lexer) { lexer->advance(lexer, false); }
static inline void skip(TSLexer *lexer)    { lexer->advance(lexer, true); }

/* ---------- identifier --------------------------------------------------- */

/*
 * Consume a single identifier part: `«…»` or `isIdFirst isIdRest*`.
 * Three out-params are vestigial from an earlier keyword-deferral
 * approach; kept so callers don't need to change shape.
 */
static bool scan_ident_part(TSLexer *lexer,
                            char *buf, size_t buf_size,
                            size_t *out_len, bool *out_is_ascii) {
  (void)buf; (void)buf_size;
  *out_len = 0;
  *out_is_ascii = true;

  int32_t c = lexer->lookahead;
  if (c == ID_BEGIN_ESCAPE) {
    *out_is_ascii = false;
    advance(lexer);
    while (lexer->lookahead != 0
        && lexer->lookahead != ID_END_ESCAPE
        && lexer->lookahead != '\n') {
      advance(lexer);
    }
    if (lexer->lookahead != ID_END_ESCAPE) return false;
    advance(lexer);
    return true;
  }
  if (!is_id_first(c)) return false;

  do {
    if (lexer->lookahead >= 0x80) *out_is_ascii = false;
    advance(lexer);
  } while (is_id_rest(lexer->lookahead));

  return true;
}

/*
 * Continue scanning an identifier after `len` chars have already been
 * consumed and buffered in `buf`. Used by the dispatch when a leading
 * character (e.g. `r`, `s`, `m`) was eaten to peek for a non-identifier
 * token but turned out to belong to an identifier after all.
 */
/*
 * Continue scanning an identifier after the first character has been
 * consumed. `seen_unusual` tracks whether anything beyond a plain ASCII
 * single-component identifier has been seen — non-ASCII, an escape, or
 * a dot-continuation. If nothing unusual appears, the scanner returns
 * false so tree-sitter's internal lexer (with its keyword-extraction)
 * handles the token instead.
 */
static bool scan_identifier_continue(TSLexer *lexer, bool seen_unusual) {
  while (is_id_rest(lexer->lookahead)) {
    if (lexer->lookahead >= 0x80) seen_unusual = true;
    advance(lexer);
  }
  lexer->mark_end(lexer);

  while (lexer->lookahead == '.') {
    advance(lexer);
    int32_t next = lexer->lookahead;
    if (next != ID_BEGIN_ESCAPE && !is_id_first(next)) break;
    seen_unusual = true;
    char dummy_buf[2];
    size_t dummy_len;
    bool dummy_ascii;
    if (!scan_ident_part(lexer, dummy_buf, sizeof(dummy_buf),
                         &dummy_len, &dummy_ascii)) break;
    lexer->mark_end(lexer);
  }

  if (!seen_unusual) return false;
  lexer->result_symbol = SCANNED_IDENT;
  return true;
}

static bool scan_identifier(TSLexer *lexer) {
  int32_t c = lexer->lookahead;
  if (c == ID_BEGIN_ESCAPE) {
    char dummy_buf[2];
    size_t dummy_len;
    bool dummy_ascii;
    if (!scan_ident_part(lexer, dummy_buf, sizeof(dummy_buf),
                         &dummy_len, &dummy_ascii)) return false;
    lexer->mark_end(lexer);
    while (lexer->lookahead == '.') {
      advance(lexer);
      int32_t next = lexer->lookahead;
      if (next != ID_BEGIN_ESCAPE && !is_id_first(next)) break;
      if (!scan_ident_part(lexer, dummy_buf, sizeof(dummy_buf),
                           &dummy_len, &dummy_ascii)) break;
      lexer->mark_end(lexer);
    }
    lexer->result_symbol = SCANNED_IDENT;
    return true;
  }
  if (!is_id_first(c)) return false;
  if (c >= 'A' && c <= 'Z' && lexer->get_column(lexer) != 0) {
    char word[6] = {0};
    size_t len = 0;
    while (lexer->lookahead < 0x80 && lexer->lookahead != '<'
        && lexer->lookahead != '>' && is_id_rest(lexer->lookahead)) {
      if (len < sizeof(word) - 1) word[len] = (char)lexer->lookahead;
      len++;
      advance(lexer);
    }
    lexer->mark_end(lexer);
    if (lexer->lookahead != '<' && lexer->lookahead != '>'
        && scan_identifier_continue(lexer, false)) return true;
    if (len < sizeof(word)
        && (strcmp(word, "Type") == 0 || strcmp(word, "Sort") == 0
         || strcmp(word, "Prop") == 0 || strcmp(word, "True") == 0
         || strcmp(word, "False") == 0)) return false;
    lexer->result_symbol = SCANNED_IDENT;
    return true;
  }
  bool seen_unusual = (c >= 0x80);
  advance(lexer);
  return scan_identifier_continue(lexer, seen_unusual);
}

/* ---------- comments ----------------------------------------------------- */

static bool scan_block_comment_start(TSLexer *lexer) {
  advance(lexer);
  if (lexer->lookahead != '-') return false;
  advance(lexer);
  return true;
}

/*
 * Consume the body of a `/- … -/` style comment, honoring nesting.
 * The opening `/-` (or `/--`, `/-!`) must already have been consumed.
 */
static bool scan_block_comment_body(TSLexer *lexer, enum TokenType kind) {
  unsigned depth = 1;
  while (depth > 0) {
    if (lexer->eof(lexer)) return false;
    if (lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '-') {
        advance(lexer);
        depth++;
      }
    } else if (lexer->lookahead == '-') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        advance(lexer);
        depth--;
      }
    } else {
      advance(lexer);
    }
  }
  lexer->mark_end(lexer);
  lexer->result_symbol = kind;
  return true;
}

/*
 * Dispatch among `/- … -/`, `/-- … -/`, `/-! … -/` based on the third
 * character after the opening `/-`. The caller has consumed nothing yet.
 */
static bool scan_block_or_doc_comment(TSLexer *lexer,
                                      const bool *valid_symbols) {
  if (!scan_block_comment_start(lexer)) return false;

  enum TokenType kind;
  if (lexer->lookahead == '-' && valid_symbols[DOC_COMMENT]) {
    advance(lexer);
    /* Avoid eating `/---` style ASCII rulers as doc comments? Lean does
       treat them as doc comments, so accept. */
    kind = DOC_COMMENT;
  } else if (lexer->lookahead == '!' && valid_symbols[MODULE_DOC_COMMENT]) {
    advance(lexer);
    kind = MODULE_DOC_COMMENT;
  } else if (valid_symbols[BLOCK_COMMENT]) {
    kind = BLOCK_COMMENT;
  } else {
    return false;
  }

  return scan_block_comment_body(lexer, kind);
}

/* ---------- raw strings -------------------------------------------------- */

/*
 * Recognize r"…", r#"…"#, r##"…"##, … with matching `#` counts. The
 * leading `r` is assumed already consumed by the dispatcher.
 */
static bool scan_raw_string_after_r(TSLexer *lexer) {
  unsigned hashes = 0;
  while (lexer->lookahead == '#') {
    advance(lexer);
    hashes++;
  }
  if (lexer->lookahead != '"') return false;
  advance(lexer);

  for (;;) {
    if (lexer->eof(lexer)) return false;
    if (lexer->lookahead == '"') {
      advance(lexer);
      unsigned seen = 0;
      while (seen < hashes && lexer->lookahead == '#') {
        advance(lexer);
        seen++;
      }
      if (seen == hashes) {
        lexer->mark_end(lexer);
        lexer->result_symbol = RAW_STRING_LITERAL;
        return true;
      }
    } else {
      advance(lexer);
    }
  }
}

/* ---------- layout (indent / dedent / newline) -------------------------- */

enum LayoutClause { NO_CLAUSE, TRY_CLAUSE, PROOF_CLAUSE };

static enum LayoutClause layout_clause(TSLexer *lexer) {
  if (lexer->lookahead != 'c' && lexer->lookahead != 'f'
      && lexer->lookahead != 'b') return NO_CLAUSE;
  char word[8];
  int n = 0;
  while (n < 7 && is_alpha_ascii(lexer->lookahead)) {
    word[n++] = (char)lexer->lookahead;
    advance(lexer);
  }
  if (is_id_rest(lexer->lookahead)) return NO_CLAUSE;
  word[n] = 0;
  if (strcmp(word, "catch") == 0 || strcmp(word, "finally") == 0) return TRY_CLAUSE;
  if (strcmp(word, "by") == 0 || strcmp(word, "from") == 0) return PROOF_CLAUSE;
  return NO_CLAUSE;
}

/*
 * If we're sitting on a newline AND any layout token is valid, walk
 * forward to the next non-blank, non-comment line and report what
 * happened to the indent level.
 *
 *   indent > top  → push, emit INDENT
 *   indent < top  → pop one, emit DEDENT (caller will re-invoke us if
 *                   more pops are needed)
 *   indent == top → emit NEWLINE
 *
 * Lines that are entirely blank or contain only a comment don't
 * participate — they're skipped, and we use the indent of the next
 * real content line.
 */
/* Return 1 for a token, -1 to rewind a peek for the internal lexer,
 * or 0 to continue external dispatch. */
static int scan_layout(struct Scanner *scanner, TSLexer *lexer,
                       const bool *valid_symbols) {
  /* A dedent changes the stack but leaves its triggering newline unread.
     Further dedents and the enclosing separator re-measure that same input;
     every zero-width token therefore changes serialized scanner state. */
  lexer->mark_end(lexer);
  bool resumes = scanner->after_comment.end != 0
    && lexer->get_column(lexer) == scanner->after_comment.end;

  /* Skip trailing spaces/tabs on the current line; we only care about
     layout once we reach a newline. */
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t'
      || lexer->lookahead == '\r') {
    skip(lexer);
  }

  /* If we're not at a newline (or EOF), no layout token applies, unless a
     block comment hid the newline before this code. */
  if (!resumes && lexer->lookahead != '\n' && !lexer->eof(lexer)) return 0;

  uint32_t indent = 0;
  bool saw_newline = false;
  for (;;) {
    if (lexer->lookahead == '\n') {
      indent = 0;
      saw_newline = true;
      skip(lexer);
    } else if (lexer->lookahead == ' ') {
      indent++;
      skip(lexer);
    } else if (lexer->lookahead == '\t') {
      indent += 8;
      skip(lexer);
    } else if (lexer->lookahead == '\r') {
      skip(lexer);
    } else if (lexer->eof(lexer)) {
      /* EOF closes every open block. */
      if (valid_symbols[DEDENT] && scanner->indents.size > 1) {
        (void)array_pop(&scanner->indents);
        lexer->result_symbol = DEDENT;
        return 1;
      }
      return 0;
    } else {
      break;
    }
  }
  if (saw_newline) scanner->after_comment = (struct CommentLayout){0};
  else if (resumes && lexer->get_column(lexer) == scanner->after_comment.code) {
    indent = scanner->after_comment.code;
  }
  else return 0;

  uint16_t top = scanner->indents.size > 0
    ? *array_back(&scanner->indents)
    : 0;

  /* `|` always continues the surrounding rule (match alt, ctor alt,
     pipe-operator) — never terminates a layout block. Suppress
     NEWLINE/DEDENT at the start of a `|`-line so the parser stays
     inside the match/inductive/etc. */
  if (lexer->lookahead == '|') return 0;

  /* Code between two levels after a comment-induced dedent starts a new
     item of the enclosing block. */
  if (!saw_newline && indent > top) indent = top;

  if (indent > top) {
    if (valid_symbols[INDENT]) {
      array_push(&scanner->indents, (uint16_t)indent);
      lexer->mark_end(lexer);
      lexer->result_symbol = INDENT;
      return 1;
    }
    if (valid_symbols[SCANNED_IDENT]
        || (!is_id_first(lexer->lookahead) && lexer->lookahead != ID_BEGIN_ESCAPE)) {
      return 0;
    }
  }

  enum TokenType layout = indent < top ? DEDENT : NEWLINE;
  if (!valid_symbols[layout]) return 0;
  if (layout == NEWLINE) lexer->mark_end(lexer);

  if (lexer->lookahead == '-') {
    advance(lexer);
    if (lexer->lookahead == '-') return -1;
  } else if (lexer->lookahead == '/' && valid_symbols[BLOCK_COMMENT]) {
    if (scan_block_comment_start(lexer)
        && lexer->lookahead != '-' && lexer->lookahead != '!'
        && scan_block_comment_body(lexer, BLOCK_COMMENT)) {
      return 1;
    }
  } else if (layout == NEWLINE) {
    enum LayoutClause clause = layout_clause(lexer);
    if (clause == TRY_CLAUSE || (indent > top && clause == PROOF_CLAUSE)) return -1;
  }
  if (layout == DEDENT) {
    (void)array_pop(&scanner->indents);
    if (!saw_newline && indent >= *array_back(&scanner->indents)
        && layout_clause(lexer) == TRY_CLAUSE) {
      scanner->after_comment = (struct CommentLayout){0};
    }
  }
  lexer->result_symbol = layout;
  return 1;
}

/* A block comment can hide the newline that layout measures: code may follow
   it on the comment's last line. Record the comment end and code columns so
   the next scan, which starts at the comment end, measures that code. Keep
   the record only when that scan emits DEDENT or NEWLINE. */
static void record_comment_layout(struct Scanner *scanner, TSLexer *lexer,
                                  const bool *valid_symbols) {
  scanner->after_comment = (struct CommentLayout){0};
  uint32_t end = lexer->get_column(lexer);
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t'
      || lexer->lookahead == '\r') {
    advance(lexer);
  }
  if (lexer->eof(lexer) || lexer->lookahead == '\n'
      || lexer->lookahead == '|' || lexer->lookahead == '/') return;
  uint32_t code = lexer->get_column(lexer);
  uint16_t top = *array_back(&scanner->indents);
  if (code > top) return;
  if (lexer->lookahead == '-') {
    advance(lexer);
    if (lexer->lookahead == '-') return;
  } else if (code == top && layout_clause(lexer) == TRY_CLAUSE) {
    return;
  }
  if (!valid_symbols[code < top ? DEDENT : NEWLINE]) return;
  scanner->after_comment = (struct CommentLayout){(uint16_t)end, (uint16_t)code};
}

/* String gaps consume exactly one physical line break. A second newline
   before content is an error, not ordinary multiline string text. */
static bool scan_string_gap(TSLexer *lexer) {
  advance(lexer);
  if (lexer->lookahead == '\r') advance(lexer);
  if (lexer->lookahead != '\n') return false;
  advance(lexer);
  while (lexer->lookahead == ' '
      || lexer->lookahead == '\t'
      || lexer->lookahead == '\r') {
    advance(lexer);
  }
  if (lexer->lookahead == '\n') return false;
  lexer->mark_end(lexer);
  lexer->result_symbol = STRING_GAP;
  return true;
}

/* ---------- dispatch ----------------------------------------------------- */

static bool scan(struct Scanner *scanner, TSLexer *lexer,
                 const bool *valid_symbols) {
  if (valid_symbols[ERROR_SENTINEL]) return false;
  if (valid_symbols[STRING_GAP] && lexer->lookahead == '\\') {
    return scan_string_gap(lexer);
  }

  /* Layout tokens have to be considered before the whitespace skip —
     they're triggered by newlines and leading-line indentation. */
  if (valid_symbols[INDENT] || valid_symbols[DEDENT] || valid_symbols[NEWLINE]) {
    int layout = scan_layout(scanner, lexer, valid_symbols);
    if (layout > 0) return true;
    if (layout < 0) return false;
  }

  /* Skip plain whitespace so the rest of the scanner's view matches
     the lexer's. */
  while (lexer->lookahead == ' '
      || lexer->lookahead == '\t'
      || lexer->lookahead == '\r'
      || lexer->lookahead == '\n') {
    skip(lexer);
  }

  /* Norm bars `‖ … ‖`. The same glyph opens and closes, disambiguated
     by parser context: prefer CLOSE (only valid once a norm is open and
     its term parsed) so non-nested `‖x‖` closes eagerly; otherwise OPEN.
     The closing token includes an adjacent `₊` or `ₑ`. */
  if (lexer->lookahead == NORM_BAR
      && (valid_symbols[NORM_OPEN] || valid_symbols[NORM_CLOSE])) {
    advance(lexer);
    if (valid_symbols[NORM_CLOSE]) {
      if (lexer->lookahead == SUBSCRIPT_PLUS || lexer->lookahead == SUBSCRIPT_E) {
        advance(lexer);
      }
      lexer->mark_end(lexer);
      lexer->result_symbol = NORM_CLOSE;
      return true;
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = NORM_OPEN;
    return true;
  }

  if ((valid_symbols[BLOCK_COMMENT]
    || valid_symbols[DOC_COMMENT]
    || valid_symbols[MODULE_DOC_COMMENT])
      && lexer->lookahead == '/') {
    if (scan_block_or_doc_comment(lexer, valid_symbols)) return true;
    return false;
  }

  /* `r` may start either a raw string or an identifier. Both can be
     valid at the same parser position, so we peek past the `r` and
     dispatch based on what follows. If neither path matches, we still
     have to consume the `r` we just ate — fall through as a 1-char
     identifier. */
  if (lexer->lookahead == 'r'
      && (valid_symbols[RAW_STRING_LITERAL] || valid_symbols[SCANNED_IDENT])) {
    advance(lexer);
    int32_t next = lexer->lookahead;
    if (valid_symbols[RAW_STRING_LITERAL]
        && (next == '"' || next == '#')) {
      return scan_raw_string_after_r(lexer);
    }
    if (valid_symbols[SCANNED_IDENT]) {
      /* Continue an identifier that already has one ASCII char. Plain
         single-component idents are handled by tree-sitter's internal
         lexer, so this path only succeeds if a dot continuation or a
         non-ASCII char shows up. */
      return scan_identifier_continue(lexer, false);
    }
    return false;
  }

  if (valid_symbols[SCANNED_IDENT]
      && (lexer->lookahead == ID_BEGIN_ESCAPE
       || is_id_first(lexer->lookahead))) {
    if (scan_identifier(lexer)) return true;
  }

  return false;
}

/* ---------- tree-sitter ABI --------------------------------------------- */

void *tree_sitter_lean_external_scanner_create(void) {
  struct Scanner *s = ts_calloc(1, sizeof(struct Scanner));
  array_init(&s->indents);
  array_push(&s->indents, 0);
  return s;
}

void tree_sitter_lean_external_scanner_destroy(void *payload) {
  struct Scanner *s = payload;
  array_delete(&s->indents);
  ts_free(s);
}

unsigned tree_sitter_lean_external_scanner_serialize(void *payload, char *buffer) {
  struct Scanner *s = payload;
  unsigned offset = 0;
  for (uint32_t i = 0;
       i < s->indents.size && offset + sizeof(uint16_t) <= TREE_SITTER_SERIALIZATION_BUFFER_SIZE;
       i++) {
    uint16_t v = *array_get(&s->indents, i);
    memcpy(buffer + offset, &v, sizeof v);
    offset += sizeof v;
  }
  /* An odd length marks a trailing comment layout record. */
  if (s->after_comment.end != 0
      && offset + sizeof s->after_comment < TREE_SITTER_SERIALIZATION_BUFFER_SIZE) {
    memcpy(buffer + offset, &s->after_comment, sizeof s->after_comment);
    offset += sizeof s->after_comment;
    buffer[offset++] = 1;
  }
  return offset;
}

void tree_sitter_lean_external_scanner_deserialize(void *payload,
                                                   const char *buffer,
                                                   unsigned length) {
  struct Scanner *s = payload;
  array_clear(&s->indents);
  s->after_comment = (struct CommentLayout){0};
  if (length >= 1 + sizeof s->after_comment
      && length % sizeof(uint16_t) != 0) {
    length -= 1 + sizeof s->after_comment;
    memcpy(&s->after_comment, buffer + length, sizeof s->after_comment);
  }
  unsigned offset = 0;
  while (offset + sizeof(uint16_t) <= length) {
    uint16_t v;
    memcpy(&v, buffer + offset, sizeof v);
    array_push(&s->indents, v);
    offset += sizeof v;
  }
  if (s->indents.size == 0) array_push(&s->indents, 0);
}

bool tree_sitter_lean_external_scanner_scan(void *payload, TSLexer *lexer,
                                            const bool *valid_symbols) {
  struct Scanner *scanner = payload;
  if (!scan(scanner, lexer, valid_symbols)) return false;
  if (lexer->result_symbol == BLOCK_COMMENT) {
    record_comment_layout(scanner, lexer, valid_symbols);
  } else if (lexer->result_symbol != DEDENT) {
    scanner->after_comment = (struct CommentLayout){0};
  }
  return true;
}
