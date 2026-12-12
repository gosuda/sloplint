#include "tree_sitter/parser.h"

enum TokenType {
  DIRECTIVE_BLANK_END,
  ERROR_SENTINEL,
};

void *tree_sitter_objc_external_scanner_create(void) { return NULL; }

void tree_sitter_objc_external_scanner_destroy(void *payload) { (void)payload; }

unsigned tree_sitter_objc_external_scanner_serialize(void *payload, char *buffer) {
  (void)payload;
  (void)buffer;
  return 0;
}

void tree_sitter_objc_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
  (void)payload;
  (void)buffer;
  (void)length;
}

static bool is_blank(int32_t c) { return c == ' ' || c == '\t'; }

// Blanks and the newline that end a directive line after a trailing block
// comment. An internal blank-led token would share its lex state with the
// next argument and start that argument on the separator.
bool tree_sitter_objc_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
  (void)payload;
  if (valid_symbols[ERROR_SENTINEL] || !valid_symbols[DIRECTIVE_BLANK_END] || !is_blank(lexer->lookahead)) {
    return false;
  }
  while (is_blank(lexer->lookahead)) {
    lexer->advance(lexer, false);
  }
  if (lexer->lookahead == '\r') {
    lexer->advance(lexer, false);
  }
  if (lexer->lookahead != '\n') {
    return false;
  }
  lexer->advance(lexer, false);
  lexer->result_symbol = DIRECTIVE_BLANK_END;
  return true;
}
