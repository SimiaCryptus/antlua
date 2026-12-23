use antlua_core::BuiltinExample;

#[must_use]
pub fn builtin_examples() -> Vec<BuiltinExample> {
    vec![
        BuiltinExample {
            id: "minijs".to_string(),
            title: "JavaScript Functions & API Migration".to_string(),
            description: "Find legacy API calls, emit structured call sites, and rewrite them with re-parse validation.".to_string(),
            grammar_name: "MiniJS".to_string(),
            grammar: MINIJS_G4.to_string(),
            start_rule: "program".to_string(),
            sample_input: MINIJS_INPUT.to_string(),
            sample_query: "(callExpr callee: (ID) @fn args: (argList) @args)".to_string(),
            sample_lua: MINIJS_LUA.to_string(),
        },
        BuiltinExample {
            id: "expr".to_string(),
            title: "Left-Recursive Expressions & Constant Folding".to_string(),
            description: "ANTLR4 precedence climbing with labeled alternatives (#MulDiv, #AddSub) and AST-driven source rewriting.".to_string(),
            grammar_name: "Expr".to_string(),
            grammar: EXPR_G4.to_string(),
            start_rule: "prog".to_string(),
            sample_input: EXPR_INPUT.to_string(),
            sample_query: "(MulDiv left: (Int) @lhs right: (Int) @rhs)".to_string(),
            sample_lua: EXPR_LUA.to_string(),
        },
        BuiltinExample {
            id: "json".to_string(),
            title: "JSON Config Auditor & Patcher".to_string(),
            description: "Inspect nested JSON configuration keys with structural queries and patch values while preserving formatting.".to_string(),
            grammar_name: "JSON".to_string(),
            grammar: JSON_G4.to_string(),
            start_rule: "json".to_string(),
            sample_input: JSON_INPUT.to_string(),
            sample_query: "(pair key: (STRING) @k val: (value) @v)".to_string(),
            sample_lua: JSON_LUA.to_string(),
        },
        BuiltinExample {
            id: "sql".to_string(),
            title: "SQL SELECT Analyzer & Guardrail".to_string(),
            description: "Extract referenced tables/columns from SQL queries and automatically append LIMIT clauses to unbounded selects.".to_string(),
            grammar_name: "MiniSQL".to_string(),
            grammar: SQL_G4.to_string(),
            start_rule: "script".to_string(),
            sample_input: SQL_INPUT.to_string(),
            sample_query: "(selectStmt table: (ID) @tbl)".to_string(),
            sample_lua: SQL_LUA.to_string(),
        },
        BuiltinExample {
            id: "graphql".to_string(),
            title: "GraphQL Query Field Inventory".to_string(),
            description: "Walk GraphQL selection sets to inventory requested fields and detect deep nesting.".to_string(),
            grammar_name: "MiniGraphQL".to_string(),
            grammar: GRAPHQL_G4.to_string(),
            start_rule: "document".to_string(),
            sample_input: GRAPHQL_INPUT.to_string(),
            sample_query: "(field name: (ID) @field_name)".to_string(),
            sample_lua: GRAPHQL_LUA.to_string(),
        },
    ]
}

#[must_use]
pub fn get_builtin(id: &str) -> Option<BuiltinExample> {
    builtin_examples()
        .into_iter()
        .find(|b| b.id.eq_ignore_ascii_case(id) || b.grammar_name.eq_ignore_ascii_case(id))
}

const MINIJS_G4: &str = r#"grammar MiniJS;

program: stmt* EOF;

stmt
    : fnDecl
    | varDecl
    | returnStmt
    | exprStmt
    ;

fnDecl
    : 'function' name=ID '(' params=paramList? ')' block
    ;

paramList: ID (',' ID)*;

block: '{' stmt* '}';

varDecl: ('const' | 'let' | 'var') name=ID '=' init=expr ';';

returnStmt: 'return' value=expr? ';';

exprStmt: expr ';';

expr
    : callee=ID '(' args=argList? ')'   # callExpr
    | obj=ID '.' prop=ID                # memberExpr
    | STRING                            # stringLit
    | NUMBER                            # numberLit
    | ID                                # identExpr
    ;

argList: expr (',' expr)*;

ID: [a-zA-Z_][a-zA-Z0-9_]*;
NUMBER: [0-9]+ ('.' [0-9]+)?;
STRING: '"' (~["\r\n])* '"' | '\'' (~['\r\n])* '\'';
LINE_COMMENT: '//' ~[\r\n]* -> channel(HIDDEN);
WS: [ \t\r\n]+ -> channel(HIDDEN);
"#;

const MINIJS_INPUT: &str = r#"// Service bootstrap (comments & formatting are preserved!)
function loadProfile(userId, db) {
  const rec = legacyFetch(userId, "users");
  const audit = legacyFetch(userId, "audit_log");
  return formatResult(rec, audit);
}
"#;

const MINIJS_LUA: &str = r#"-- 1. Inventory all function declarations
tree:query("(fnDecl name: (ID) @name)", function(m)
  emit({
    kind = "function",
    name = m.name:text(),
    line = m.name:span().start_line,
  })
end)

-- 2. Rewrite legacyFetch(id, table) -> modernFetch({ id = ..., table = ... })
rewrite {
  query = "(callExpr callee: (ID) @fn args: (argList) @args)",
  where = function(m)
    return m.fn:text() == "legacyFetch"
  end,
  replace = function(m)
    emit({
      kind = "migrated_call",
      callee = m.fn:text(),
      line = m.fn:span().start_line,
      args = m.args:text(),
    })
    return "modernFetch(" .. m.args:text() .. ")"
  end,
}
"#;

const EXPR_G4: &str = r#"grammar Expr;

prog: stat+ EOF;

stat
    : name=ID '=' value=expr ';'   # Assign
    | expr ';'                     # Eval
    ;

expr
    : left=expr op=('*' | '/') right=expr   # MulDiv
    | left=expr op=('+' | '-') right=expr   # AddSub
    | '(' inner=expr ')'                    # Parens
    | INT                                   # Int
    | ID                                    # Id
    ;

ID: [a-zA-Z_][a-zA-Z0-9_]*;
INT: [0-9]+;
WS: [ \t\r\n]+ -> channel(HIDDEN);
"#;

const EXPR_INPUT: &str = r#"width = 16 * 4 + 8;
height = 10 + 3 * 5;
area = width * height;
"#;

const EXPR_LUA: &str = r#"-- Constant-fold integer MulDiv nodes directly in source
tree:query("(MulDiv left: (Int) @lhs right: (Int) @rhs)", function(m)
  local a = tonumber(m.lhs:text())
  local b = tonumber(m.rhs:text())
  local op = m.root:field("op"):text()
  local folded = (op == "*") and (a * b) or math.floor(a / b)
  emit({
    kind = "constant_fold",
    expr = m.root:text(),
    result = folded,
    line = m.root:span().start_line,
  })
  edits:replace(m.root, tostring(folded))
end)
"#;

const JSON_G4: &str = r#"grammar JSON;

json: value EOF;

obj
    : '{' pair (',' pair)* '}'
    | '{' '}'
    ;

pair: key=STRING ':' val=value;

arr
    : '[' value (',' value)* ']'
    | '[' ']'
    ;

value
    : STRING   # JsonString
    | NUMBER   # JsonNumber
    | obj      # JsonObject
    | arr      # JsonArray
    | 'true'   # JsonTrue
    | 'false'  # JsonFalse
    | 'null'   # JsonNull
    ;

STRING: '"' ( '\\' . | ~["\\\r\n] )* '"';
NUMBER: '-'? [0-9]+ ('.' [0-9]+)?;
WS: [ \t\r\n]+ -> channel(HIDDEN);
"#;

const JSON_INPUT: &str = r#"{
  "service": "antlua-gateway",
  "debug": true,
  "retries": 3,
  "endpoints": ["https://api.example.com", "http://legacy.internal"]
}
"#;

const JSON_LUA: &str = r#"-- Audit JSON keys and disable debug mode safely
tree:query("(pair key: (STRING) @k val: (value) @v)", function(m)
  local key = m.k:text()
  emit({
    key = key,
    value = m.v:text(),
    value_type = m.v:type(),
    line = m.k:span().start_line,
  })
  if key == '"debug"' and m.v:text() == "true" then
    edits:replace(m.v, "false")
  end
end)
"#;

const SQL_G4: &str = r#"grammar MiniSQL;

script: selectStmt+ EOF;

selectStmt
    : 'SELECT' cols=colList 'FROM' table=ID whereClause? limitClause? ';'
    ;

colList: colItem (',' colItem)*;
colItem: '*' | ID;
whereClause: 'WHERE' col=ID '=' val=(INT | STRING);
limitClause: 'LIMIT' count=INT;

ID: [a-zA-Z_][a-zA-Z0-9_]*;
INT: [0-9]+;
STRING: '\'' (~['\r\n])* '\'';
WS: [ \t\r\n]+ -> channel(HIDDEN);
"#;

const SQL_INPUT: &str = r#"SELECT id, email FROM users WHERE active = 1;
SELECT * FROM audit_events LIMIT 50;
"#;

const SQL_LUA: &str = r#"-- Audit SELECT statements and add LIMIT 100 to unbounded queries
tree:query("(selectStmt table: (ID) @tbl)", function(m)
  local has_limit = false
  for _, child in ipairs(m.root:children()) do
    if child:type() == "limitClause" then
      has_limit = true
    end
  end
  emit({
    table = m.tbl:text(),
    has_limit = has_limit,
    line = m.root:span().start_line,
  })
  if not has_limit then
    local semi = m.root:children()[#m.root:children()]
    edits:insert_before(semi, " LIMIT 100")
  end
end)
"#;

const GRAPHQL_G4: &str = r#"grammar MiniGraphQL;

document: operation+ EOF;

operation: ('query' | 'mutation') name=ID? selectionSet;

selectionSet: '{' field+ '}';

field: name=ID selectionSet?;

ID: [a-zA-Z_][a-zA-Z0-9_]*;
WS: [ \t\r\n,]+ -> channel(HIDDEN);
"#;

const GRAPHQL_INPUT: &str = r#"query GetUserProfile {
  user {
    id
    email
    teams {
      id
      name
    }
  }
}
"#;

const GRAPHQL_LUA: &str = r#"-- Walk selection sets and emit every field with nesting depth
local function depth_of(node)
  local d = 0
  local cur = node:parent()
  while cur ~= nil do
    if cur:type() == "selectionSet" then
      d = d + 1
    end
    cur = cur:parent()
  end
  return d
end

tree:query("(field name: (ID) @name)", function(m)
  emit({
    field = m.name:text(),
    depth = depth_of(m.root),
    line = m.name:span().start_line,
  })
end)
"#;
