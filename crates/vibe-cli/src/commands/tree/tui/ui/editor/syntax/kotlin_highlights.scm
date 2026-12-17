; Original rules for tree-sitter-kotlin-ng 1.1.0.
; Specific names precede the identifier fallback.
[(line_comment) (block_comment) (shebang)] @comment
[(character_literal) (string_literal) (multiline_string_literal)] @string
(escape_sequence) @escape
[(number_literal) (float_literal)] @number
((identifier) @constant.builtin (#any-of? @constant.builtin "true" "false" "null"))
(enum_entry (identifier) @constant)

"@" @attribute
(use_site_target) @attribute
(annotation (user_type (identifier) @attribute))
(annotation (constructor_invocation (user_type (identifier) @attribute)))
(file_annotation (user_type (identifier) @attribute))
(file_annotation (constructor_invocation (user_type (identifier) @attribute)))

(class_declaration name: (identifier) @type)
(object_declaration (identifier) @type)
(type_alias (identifier) @type)
(type_parameter (identifier) @type)
(user_type (identifier) @type)
(class_body (function_declaration name: (identifier) @function.method))
(function_declaration name: (identifier) @function)
(call_expression (navigation_expression (identifier) @function.method .))
((call_expression (identifier) @type) (#match? @type "^[A-Z]"))
(call_expression (identifier) @function)
(parameter (identifier) @variable.parameter)
(class_parameter (identifier) @variable.parameter)
(lambda_parameters (variable_declaration (identifier) @variable.parameter))
(label) @label
(identifier) @variable

[
  "package" "import" "as" "as?" "by" "where" "is" "!is" "in" "!in" "out"
  "fun" "val" "var" "class" "interface" "object" "typealias" "companion"
  "constructor" "init" "get" "set" "this" "this@" "super" "super@"
  "abstract" "actual" "annotation" "const" "crossinline" "data" "dynamic"
  "enum" "expect" "external" "final" "infix" "inline" "inner" "internal"
  "lateinit" "noinline" "open" "operator" "override" "private" "protected"
  "public" "sealed" "suspend" "tailrec" "value" "vararg" (reification_modifier)
  "if" "else" "when" "do" "while" "for" "return" "return@"
  "throw" "try" "catch" "finally"
] @keyword
((identifier) @keyword (#any-of? @keyword "break" "continue"))
[
  "=" "+=" "-=" "*=" "/=" "%=" "+" "-" "*" "/" "%" "++" "--"
  "==" "!=" "===" "!==" "<" ">" "<=" ">=" "!" "!!" "&&" "||" "&"
  "?" "?:" "?." "::" "->" ".." "..<"
] @operator
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["." "," ":" ";"] @punctuation.delimiter
["$" "${"] @punctuation.special
