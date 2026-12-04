//! The Stage 0 AIR lexer and parser.
//!
//! The grammar is frozen by [RFC
//! 0003](../../../docs/rfc/0003-air-grammar-and-type-system.md) and owned by
//! `docs/05-adaptive-ir.md`. The parser is a hand-written recursive descent over
//! a small token stream; it produces the [`Document`](crate::Document) tree and
//! nothing else. Type checking, dependency resolution and the permission and
//! resource checks are the validator's job.

use core::fmt;

use crate::ast::{
    Assertion, BodyItem, CapabilityDecl, CapabilityId, Comparator, Connection, Declaration,
    Document, Field, FileAccess, FilePermission, InterfaceDecl, Literal, MigrationDecl,
    NetDirection, NetworkPermission, Number, Panel, Passing, Permission, PlanDecl, PlanItem,
    PortRef, QualifiedName, ReplaceDecl, Resource, ResourceName, SchemaVersion, Setting, TypeDecl,
    TypeRef, Unit, WorkspaceDecl, WorkspaceItem,
};

/// An error found while lexing or parsing an AIR document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// A human-readable description of the problem.
    pub message: String,
    /// The zero-based character offset in the source where it was found.
    pub offset: usize,
}

impl ParseError {
    fn new(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at character {})", self.message, self.offset)
    }
}

impl std::error::Error for ParseError {}

/// Parses one AIR document.
///
/// # Errors
///
/// Returns a [`ParseError`] when the source is not a well-formed document
/// against the frozen Stage 0 grammar.
pub fn parse(source: &str) -> Result<Document, ParseError> {
    let tokens = tokenize(source)?;
    Parser { tokens, pos: 0 }.document()
}

/// A lexical token.
#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
    /// An identifier or keyword.
    Ident(String),
    /// A decoded string literal.
    Str(String),
    /// An integer literal, keeping its optional leading `-`.
    Number(String),
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `;`
    Semi,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `?`
    Question,
    /// `.`
    Dot,
    /// `:`
    Colon,
    /// `::`
    ColonColon,
    /// `->`
    Arrow,
    /// `%`
    Percent,
    /// The end of the input.
    Eof,
}

/// A token and where it started.
#[derive(Clone, Debug, PartialEq)]
struct Token {
    kind: TokenKind,
    offset: usize,
}

/// Splits `source` into tokens.
fn tokenize(source: &str) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = source.chars().collect();
    let mut lexer = Lexer {
        src: &chars,
        pos: 0,
    };
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next_token()?;
        let done = token.kind == TokenKind::Eof;
        tokens.push(token);
        if done {
            break;
        }
    }
    Ok(tokens)
}

/// The lexer state: the source characters and the cursor.
struct Lexer<'a> {
    src: &'a [char],
    pos: usize,
}

impl Lexer<'_> {
    /// Produces the next token.
    fn next_token(&mut self) -> Result<Token, ParseError> {
        self.skip_trivia();
        let offset = self.pos;
        let Some(c) = self.peek() else {
            return Ok(Token {
                kind: TokenKind::Eof,
                offset,
            });
        };
        let kind = match c {
            '{' => self.symbol(TokenKind::LBrace),
            '}' => self.symbol(TokenKind::RBrace),
            ';' => self.symbol(TokenKind::Semi),
            '?' => self.symbol(TokenKind::Question),
            '.' => self.symbol(TokenKind::Dot),
            '%' => self.symbol(TokenKind::Percent),
            ':' => {
                self.bump();
                if self.eat(':') {
                    TokenKind::ColonColon
                } else {
                    TokenKind::Colon
                }
            }
            '=' => {
                self.bump();
                if self.eat('=') {
                    TokenKind::EqEq
                } else {
                    TokenKind::Eq
                }
            }
            '!' => {
                self.bump();
                if self.eat('=') {
                    TokenKind::BangEq
                } else {
                    return Err(ParseError::new("expected `=` after `!`", offset));
                }
            }
            '<' => {
                self.bump();
                if self.eat('=') {
                    TokenKind::Le
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                self.bump();
                if self.eat('=') {
                    TokenKind::Ge
                } else {
                    TokenKind::Gt
                }
            }
            '-' => {
                if self.peek_at(1) == Some('>') {
                    self.bump();
                    self.bump();
                    TokenKind::Arrow
                } else if self.peek_at(1).is_some_and(|n| n.is_ascii_digit()) {
                    self.number()
                } else {
                    return Err(ParseError::new("unexpected `-`", offset));
                }
            }
            '"' => TokenKind::Str(self.string()?),
            c if c.is_ascii_digit() => self.number(),
            c if c.is_ascii_alphabetic() => self.identifier(),
            other => {
                return Err(ParseError::new(
                    format!("unexpected character `{other}`"),
                    offset,
                ));
            }
        };
        Ok(Token { kind, offset })
    }

    /// Consumes one punctuation character into `kind`.
    fn symbol(&mut self, kind: TokenKind) -> TokenKind {
        self.bump();
        kind
    }

    /// Reads an integer literal, including an optional leading `-`.
    fn number(&mut self) -> TokenKind {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.bump();
        }
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        TokenKind::Number(self.src[start..self.pos].iter().collect())
    }

    /// Reads an identifier: a leading letter, then letters, digits and
    /// underscores (RFC 0003 §2). `re-derive` is the only token that contains a
    /// hyphen, so the lexer reads it as one word.
    fn identifier(&mut self) -> TokenKind {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if !(c.is_ascii_alphanumeric() || c == '_') {
                break;
            }
            self.bump();
        }
        let re_derive = self.src[start..self.pos] == ['r', 'e']
            && self.src.get(self.pos..self.pos + 7)
                == Some(&['-', 'd', 'e', 'r', 'i', 'v', 'e'][..])
            && !self
                .src
                .get(self.pos + 7)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_');
        if re_derive {
            self.pos += 7;
        }
        TokenKind::Ident(self.src[start..self.pos].iter().collect())
    }

    /// Reads a string literal and decodes its escapes.
    fn string(&mut self) -> Result<String, ParseError> {
        let open = self.pos;
        self.bump();
        let mut value = String::new();
        loop {
            match self.bump() {
                None => return Err(ParseError::new("unterminated string", open)),
                Some('"') => break,
                Some('\\') => {
                    let escape_at = self.pos - 1;
                    let decoded = match self.bump() {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some('\\') => '\\',
                        Some('"') => '"',
                        Some(other) => {
                            return Err(ParseError::new(
                                format!("unknown escape `\\{other}`"),
                                escape_at,
                            ));
                        }
                        None => return Err(ParseError::new("unterminated string", open)),
                    };
                    value.push(decoded);
                }
                Some(c) => value.push(c),
            }
        }
        Ok(value)
    }

    /// Skips whitespace and `//` comments.
    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.bump();
                    }
                }
                _ => break,
            }
        }
    }

    /// Returns the character at the cursor.
    fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    /// Returns the character `ahead` positions past the cursor.
    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.src.get(self.pos + ahead).copied()
    }

    /// Advances the cursor, returning the character it left behind.
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    /// Consumes `expected` if it is next.
    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
}

/// The recursive-descent parser over the token stream.
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    /// `document = schema, declaration, EOF`.
    fn document(mut self) -> Result<Document, ParseError> {
        let schema = self.schema()?;
        let declaration = self.declaration()?;
        if self.peek_kind() != &TokenKind::Eof {
            return Err(self.error("expected end of document"));
        }
        Ok(Document {
            schema,
            declaration,
        })
    }

    /// `schema = "air", integer, ".", integer, ";"`.
    fn schema(&mut self) -> Result<SchemaVersion, ParseError> {
        self.expect_keyword("air")?;
        let major = self.expect_u32("a major version")?;
        self.expect_symbol(&TokenKind::Dot, "`.` in the schema version")?;
        let minor = self.expect_u32("a minor version")?;
        self.expect_symbol(&TokenKind::Semi, "`;` after the schema version")?;
        Ok(SchemaVersion::new(major, minor))
    }

    /// `declaration = workspace | plan`.
    fn declaration(&mut self) -> Result<Declaration, ParseError> {
        if self.eat_keyword("workspace") {
            Ok(Declaration::Workspace(self.workspace_rest()?))
        } else if self.eat_keyword("plan") {
            Ok(Declaration::Plan(self.plan_rest()?))
        } else {
            Err(self.error("expected `workspace` or `plan`"))
        }
    }

    /// The rest of a workspace, after the `workspace` keyword.
    fn workspace_rest(&mut self) -> Result<WorkspaceDecl, ParseError> {
        let name = self.expect_string("a workspace name")?;
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut items = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            items.push(self.workspace_item()?);
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(WorkspaceDecl { name, items })
    }

    /// One `workspace-item`.
    fn workspace_item(&mut self) -> Result<WorkspaceItem, ParseError> {
        if self.eat_keyword("goal") {
            Ok(WorkspaceItem::Goal(self.expect_string("a goal")?))
        } else if self.eat_keyword("type") {
            Ok(WorkspaceItem::Type(self.type_decl_rest()?))
        } else if self.eat_keyword("capability") {
            Ok(WorkspaceItem::Capability(self.capability_rest()?))
        } else if self.eat_keyword("connect") {
            Ok(WorkspaceItem::Connect(self.connect_rest()?))
        } else if self.eat_keyword("interface") {
            Ok(WorkspaceItem::Interface(self.interface_rest()?))
        } else if self.eat_keyword("permission") {
            Ok(WorkspaceItem::Permission(self.permission_rest()?))
        } else if self.eat_keyword("resource") {
            Ok(WorkspaceItem::Resource(self.resource_rest()?))
        } else {
            Err(self.error("expected a workspace item"))
        }
    }

    /// The rest of a Capability, after the `capability` keyword.
    fn capability_rest(&mut self) -> Result<CapabilityDecl, ParseError> {
        let capability = self.capability_id()?;
        self.expect_keyword("as")?;
        let alias = self.expect_ident("a Capability alias")?;
        let body = self.optional_body()?;
        let gate = self.optional_gate()?;
        Ok(CapabilityDecl {
            capability,
            alias,
            body,
            gate,
        })
    }

    /// A Capability body, if one is present.
    fn optional_body(&mut self) -> Result<Vec<BodyItem>, ParseError> {
        if self.at(&TokenKind::LBrace) {
            self.body()
        } else {
            Ok(Vec::new())
        }
    }

    /// A gate, if one is present.
    fn optional_gate(&mut self) -> Result<Option<Assertion>, ParseError> {
        if self.eat_keyword("when") {
            Ok(Some(self.assertion()?))
        } else {
            Ok(None)
        }
    }

    /// `body = "{", { body-item, ";" }, "}"`.
    fn body(&mut self) -> Result<Vec<BodyItem>, ParseError> {
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut items = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            items.push(self.body_item()?);
            self.expect_symbol(&TokenKind::Semi, "`;` after a body item")?;
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(items)
    }

    /// One `body-item`.
    fn body_item(&mut self) -> Result<BodyItem, ParseError> {
        if self.eat_keyword("requires") {
            Ok(BodyItem::Requires(self.assertion()?))
        } else if self.eat_keyword("ensures") {
            Ok(BodyItem::Ensures(self.assertion()?))
        } else {
            let name = self.expect_ident("a setting name")?;
            self.expect_symbol(&TokenKind::Eq, "`=`")?;
            let value = self.literal()?;
            Ok(BodyItem::Setting(Setting { name, value }))
        }
    }

    /// `assertion = port-ref, comparator, literal`.
    fn assertion(&mut self) -> Result<Assertion, ParseError> {
        let port = self.port_ref()?;
        let comparator = self.comparator()?;
        let value = self.literal()?;
        Ok(Assertion {
            port,
            comparator,
            value,
        })
    }

    /// A comparator symbol.
    fn comparator(&mut self) -> Result<Comparator, ParseError> {
        let comparator = match self.peek_kind() {
            TokenKind::EqEq => Comparator::Eq,
            TokenKind::BangEq => Comparator::Ne,
            TokenKind::Lt => Comparator::Lt,
            TokenKind::Le => Comparator::Le,
            TokenKind::Gt => Comparator::Gt,
            TokenKind::Ge => Comparator::Ge,
            _ => return Err(self.error("expected a comparator")),
        };
        self.bump();
        Ok(comparator)
    }

    /// `port-ref = identifier, ".", identifier`.
    fn port_ref(&mut self) -> Result<PortRef, ParseError> {
        let alias = self.expect_ident("a port alias")?;
        self.expect_symbol(&TokenKind::Dot, "`.` in a port reference")?;
        let port = self.expect_ident("a port name")?;
        Ok(PortRef { alias, port })
    }

    /// The rest of a connection, after the `connect` keyword.
    fn connect_rest(&mut self) -> Result<Connection, ParseError> {
        let from = self.port_ref()?;
        self.expect_symbol(&TokenKind::Arrow, "`->`")?;
        let to = self.port_ref()?;
        let passing = if self.eat_keyword("by") {
            self.passing()?
        } else {
            Passing::default()
        };
        Ok(Connection { from, to, passing })
    }

    /// A data-passing mode, after `by`.
    fn passing(&mut self) -> Result<Passing, ParseError> {
        if self.eat_keyword("value") {
            Ok(Passing::Value)
        } else if self.eat_keyword("reference") {
            Ok(Passing::Reference)
        } else if self.eat_keyword("streaming") {
            Ok(Passing::Streaming)
        } else {
            Err(self.error("expected `value`, `reference` or `streaming`"))
        }
    }

    /// The rest of an interface block, after the `interface` keyword.
    fn interface_rest(&mut self) -> Result<InterfaceDecl, ParseError> {
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut panels = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            panels.push(self.panel()?);
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(InterfaceDecl { panels })
    }

    /// `panel = "panel", string, "{", { identifier }, "}"`.
    fn panel(&mut self) -> Result<Panel, ParseError> {
        self.expect_keyword("panel")?;
        let name = self.expect_string("a panel name")?;
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut capabilities = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            capabilities.push(self.expect_ident("a Capability alias")?);
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(Panel { name, capabilities })
    }

    /// The rest of a permission, after the `permission` keyword.
    fn permission_rest(&mut self) -> Result<Permission, ParseError> {
        let permission = if self.eat_keyword("file") {
            let access = self.file_access()?;
            let scope = self.optional_string()?;
            Permission::File(FilePermission { access, scope })
        } else if self.eat_keyword("network") {
            let direction = self.net_direction()?;
            let destination = self.optional_string()?;
            Permission::Network(NetworkPermission {
                direction,
                destination,
            })
        } else {
            return Err(self.error("expected `file` or `network`"));
        };
        self.expect_symbol(&TokenKind::Semi, "`;` after a permission")?;
        Ok(permission)
    }

    /// A file access mode.
    fn file_access(&mut self) -> Result<FileAccess, ParseError> {
        if self.eat_keyword("read") {
            Ok(FileAccess::Read)
        } else if self.eat_keyword("write") {
            Ok(FileAccess::Write)
        } else if self.eat_keyword("create") {
            Ok(FileAccess::Create)
        } else if self.eat_keyword("delete") {
            Ok(FileAccess::Delete)
        } else {
            Err(self.error("expected `read`, `write`, `create` or `delete`"))
        }
    }

    /// A network direction.
    fn net_direction(&mut self) -> Result<NetDirection, ParseError> {
        if self.eat_keyword("in") {
            Ok(NetDirection::In)
        } else if self.eat_keyword("out") {
            Ok(NetDirection::Out)
        } else if self.eat_keyword("inout") {
            Ok(NetDirection::InOut)
        } else {
            Err(self.error("expected `in`, `out` or `inout`"))
        }
    }

    /// The rest of a resource, after the `resource` keyword.
    fn resource_rest(&mut self) -> Result<Resource, ParseError> {
        let name = self.resource_name()?;
        self.expect_symbol(&TokenKind::Eq, "`=`")?;
        let amount = self.number()?;
        let unit = self.optional_unit()?;
        self.expect_symbol(&TokenKind::Semi, "`;` after a resource")?;
        Ok(Resource { name, amount, unit })
    }

    /// A resource name.
    fn resource_name(&mut self) -> Result<ResourceName, ParseError> {
        if self.eat_keyword("cpu") {
            Ok(ResourceName::Cpu)
        } else if self.eat_keyword("memory") {
            Ok(ResourceName::Memory)
        } else if self.eat_keyword("gpu") {
            Ok(ResourceName::Gpu)
        } else if self.eat_keyword("power") {
            Ok(ResourceName::Power)
        } else {
            Err(self.error("expected `cpu`, `memory`, `gpu` or `power`"))
        }
    }

    /// A resource unit, if one is present.
    fn optional_unit(&mut self) -> Result<Option<Unit>, ParseError> {
        let unit = if self.at(&TokenKind::Percent) {
            self.bump();
            Some(Unit::Percent)
        } else if let TokenKind::Ident(word) = self.peek_kind().clone() {
            let parsed = match word.as_str() {
                "ms" => Some(Unit::Milliseconds),
                "s" => Some(Unit::Seconds),
                "MB" => Some(Unit::Megabytes),
                "GB" => Some(Unit::Gigabytes),
                "W" => Some(Unit::Watts),
                _ => None,
            };
            if parsed.is_some() {
                self.bump();
            }
            parsed
        } else {
            None
        };
        Ok(unit)
    }

    /// The rest of a type declaration, after the `type` keyword.
    fn type_decl_rest(&mut self) -> Result<TypeDecl, ParseError> {
        let name = self.qualified_name()?;
        let structural = self.eat_keyword("structural");
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            fields.push(self.field()?);
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(TypeDecl {
            name,
            structural,
            fields,
        })
    }

    /// `field = identifier, [ "?" ], ":", type-ref, [ "=", literal ], ";"`.
    fn field(&mut self) -> Result<Field, ParseError> {
        let name = self.expect_ident("a field name")?;
        let optional = self.eat(&TokenKind::Question);
        self.expect_symbol(&TokenKind::Colon, "`:` after a field name")?;
        let ty = self.type_ref()?;
        let default = if self.eat(&TokenKind::Eq) {
            Some(self.literal()?)
        } else {
            None
        };
        self.expect_symbol(&TokenKind::Semi, "`;` after a field")?;
        Ok(Field {
            name,
            optional,
            ty,
            default,
        })
    }

    /// `type-ref = ( "Option", "<", type-ref, ">" ) | qualified-name`.
    fn type_ref(&mut self) -> Result<TypeRef, ParseError> {
        if self.at_keyword("Option") && self.peek_ahead(1) == &TokenKind::Lt {
            self.bump();
            self.bump();
            let inner = self.type_ref()?;
            self.expect_symbol(&TokenKind::Gt, "`>`")?;
            Ok(TypeRef::Option(Box::new(inner)))
        } else {
            Ok(TypeRef::Named(self.qualified_name()?))
        }
    }

    /// `qualified-name = identifier, { "::", identifier }`.
    fn qualified_name(&mut self) -> Result<QualifiedName, ParseError> {
        let mut segments = vec![self.expect_ident("a name")?];
        while self.eat(&TokenKind::ColonColon) {
            segments.push(self.expect_ident("a name segment")?);
        }
        Ok(QualifiedName::new(segments))
    }

    /// `capability-id = identifier, { ".", identifier }`.
    fn capability_id(&mut self) -> Result<CapabilityId, ParseError> {
        let mut segments = vec![self.expect_ident("a Capability ID")?];
        while self.eat(&TokenKind::Dot) {
            segments.push(self.expect_ident("a Capability ID segment")?);
        }
        Ok(CapabilityId::new(segments))
    }

    /// A literal value.
    fn literal(&mut self) -> Result<Literal, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Str(text) => {
                self.bump();
                Ok(Literal::String(text))
            }
            TokenKind::Number(_) => match self.number()? {
                Number::Int(value) => Ok(Literal::Int(value)),
                Number::Float(value) => Ok(Literal::Float(value)),
            },
            TokenKind::Ident(word) if word == "true" || word == "false" => {
                self.bump();
                Ok(Literal::Bool(word == "true"))
            }
            _ => Err(self.error("expected a literal")),
        }
    }

    /// A number: an integer, or an integer and a fractional part.
    fn number(&mut self) -> Result<Number, ParseError> {
        let offset = self.here();
        let whole = self.expect_number("a number")?;
        if self.at(&TokenKind::Dot) && matches!(self.peek_ahead(1), TokenKind::Number(_)) {
            self.bump();
            let fraction = self.expect_number("digits after `.`")?;
            let text = format!("{whole}.{fraction}");
            text.parse::<f64>()
                .map(Number::Float)
                .map_err(|_| ParseError::new(format!("invalid float `{text}`"), offset))
        } else {
            whole
                .parse::<i64>()
                .map(Number::Int)
                .map_err(|_| ParseError::new(format!("invalid integer `{whole}`"), offset))
        }
    }

    /// The rest of a plan, after the `plan` keyword.
    fn plan_rest(&mut self) -> Result<PlanDecl, ParseError> {
        self.expect_keyword("extend")?;
        let base = self.expect_string("a workspace name")?;
        self.expect_symbol(&TokenKind::LBrace, "`{`")?;
        let mut items = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            items.push(self.plan_item()?);
        }
        self.expect_symbol(&TokenKind::RBrace, "`}`")?;
        Ok(PlanDecl { base, items })
    }

    /// One `plan-item`.
    fn plan_item(&mut self) -> Result<PlanItem, ParseError> {
        if self.eat_keyword("goal") {
            Ok(PlanItem::Goal(self.expect_string("a goal")?))
        } else if self.eat_keyword("type") {
            Ok(PlanItem::Type(self.type_decl_rest()?))
        } else if self.eat_keyword("add") {
            self.expect_keyword("capability")?;
            Ok(PlanItem::Add(self.capability_rest()?))
        } else if self.eat_keyword("replace") {
            Ok(PlanItem::Replace(self.replace_rest()?))
        } else if self.eat_keyword("connect") {
            Ok(PlanItem::Connect(self.connect_rest()?))
        } else if self.eat_keyword("interface") {
            Ok(PlanItem::Interface(self.interface_rest()?))
        } else if self.eat_keyword("permission") {
            Ok(PlanItem::Permission(self.permission_rest()?))
        } else if self.eat_keyword("resource") {
            Ok(PlanItem::Resource(self.resource_rest()?))
        } else if self.eat_keyword("migrate") {
            Ok(PlanItem::Migrate(self.migration_rest()?))
        } else {
            Err(self.error("expected a plan item"))
        }
    }

    /// The rest of a replace, after the `replace` keyword.
    fn replace_rest(&mut self) -> Result<ReplaceDecl, ParseError> {
        let alias = self.expect_ident("a Capability alias")?;
        self.expect_keyword("with")?;
        let capability = self.capability_id()?;
        let body = self.optional_body()?;
        let gate = self.optional_gate()?;
        Ok(ReplaceDecl {
            alias,
            capability,
            body,
            gate,
        })
    }

    /// The rest of a migration, after the `migrate` keyword.
    fn migration_rest(&mut self) -> Result<MigrationDecl, ParseError> {
        let from = self.expect_ident("a Capability alias")?;
        self.expect_symbol(&TokenKind::Arrow, "`->`")?;
        let to = self.expect_ident("a Capability alias")?;
        let by_re_derive = if self.eat_keyword("by") {
            self.expect_keyword("re-derive")?;
            true
        } else {
            false
        };
        Ok(MigrationDecl {
            from,
            to,
            by_re_derive,
        })
    }

    /// A string literal, if one is present.
    fn optional_string(&mut self) -> Result<Option<String>, ParseError> {
        if matches!(self.peek_kind(), TokenKind::Str(_)) {
            Ok(Some(self.expect_string("a string")?))
        } else {
            Ok(None)
        }
    }

    /// Reads an unsigned integer.
    fn expect_u32(&mut self, what: &str) -> Result<u32, ParseError> {
        let offset = self.here();
        let text = self.expect_number(what)?;
        text.parse::<u32>()
            .map_err(|_| ParseError::new(format!("invalid number `{text}`"), offset))
    }

    /// Reads an identifier token.
    fn expect_ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Ident(text) => {
                self.bump();
                Ok(text)
            }
            _ => Err(self.error(format!("expected {what}"))),
        }
    }

    /// Reads a string literal.
    fn expect_string(&mut self, what: &str) -> Result<String, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Str(text) => {
                self.bump();
                Ok(text)
            }
            _ => Err(self.error(format!("expected {what}"))),
        }
    }

    /// Reads an integer token, keeping its text.
    fn expect_number(&mut self, what: &str) -> Result<String, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Number(text) => {
                self.bump();
                Ok(text)
            }
            _ => Err(self.error(format!("expected {what}"))),
        }
    }

    /// Reads a keyword.
    fn expect_keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        if self.eat_keyword(keyword) {
            Ok(())
        } else {
            Err(self.error(format!("expected `{keyword}`")))
        }
    }

    /// Consumes `keyword` if it is next.
    fn eat_keyword(&mut self, keyword: &str) -> bool {
        if self.at_keyword(keyword) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Whether the next token is `keyword`.
    fn at_keyword(&self, keyword: &str) -> bool {
        matches!(self.peek_kind(), TokenKind::Ident(text) if text == keyword)
    }

    /// Reads a punctuation token.
    fn expect_symbol(&mut self, kind: &TokenKind, what: &str) -> Result<(), ParseError> {
        if self.at(kind) {
            self.bump();
            Ok(())
        } else {
            Err(self.error(format!("expected {what}")))
        }
    }

    /// Whether the next token is `kind`.
    fn at(&self, kind: &TokenKind) -> bool {
        self.peek_kind() == kind
    }

    /// Consumes `kind` if it is next.
    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// The kind of the next token.
    fn peek_kind(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    /// The kind of the token `ahead` positions past the cursor.
    fn peek_ahead(&self, ahead: usize) -> &TokenKind {
        let index = (self.pos + ahead).min(self.tokens.len() - 1);
        &self.tokens[index].kind
    }

    /// The offset of the next token.
    fn here(&self) -> usize {
        self.tokens[self.pos].offset
    }

    /// Advances past the next token, returning a copy of it.
    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    /// Builds an error at the next token.
    fn error(&self, message: impl Into<String>) -> ParseError {
        ParseError::new(message, self.here())
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::ast::*;

    const WORKSPACE: &str = r#"
air 0.1;

workspace "sales-analysis" {
    goal "Analyse sales.csv and show the data"

    capability csv.reader as reader { source = "sales.csv"; }
    capability data.viewer as viewer

    connect reader.rows -> viewer.input

    interface {
        panel "data" { viewer }
    }
}
"#;

    const PLAN: &str = r#"
air 0.1;

plan extend "sales-analysis" {
    add capability stats.correlation as corr
    add capability chart.scatter as scatter

    connect reader.rows -> corr.input
    connect corr.result -> scatter.input

    interface {
        panel "correlation" { scatter }
    }
}
"#;

    #[test]
    fn parses_the_canonical_workspace() {
        let document = parse(WORKSPACE).expect("workspace should parse");
        assert_eq!(document.schema, SchemaVersion::new(0, 1));
        let Declaration::Workspace(workspace) = &document.declaration else {
            panic!("expected a workspace");
        };
        assert_eq!(workspace.name, "sales-analysis");
        assert_eq!(workspace.items.len(), 5);
        assert_eq!(workspace.capabilities().count(), 2);

        let reader = workspace.capabilities().next().unwrap();
        assert_eq!(reader.capability.to_string(), "csv.reader");
        assert_eq!(reader.alias, "reader");
        assert_eq!(
            reader.body,
            vec![BodyItem::Setting(Setting {
                name: "source".to_string(),
                value: Literal::String("sales.csv".to_string()),
            })]
        );
        assert_eq!(reader.gate, None);

        let connection = workspace
            .items
            .iter()
            .find_map(|item| match item {
                WorkspaceItem::Connect(connection) => Some(connection),
                _ => None,
            })
            .unwrap();
        assert_eq!(connection.from, PortRef::new("reader", "rows"));
        assert_eq!(connection.to, PortRef::new("viewer", "input"));
        assert_eq!(connection.passing, Passing::Value);
    }

    #[test]
    fn parses_the_canonical_plan() {
        let document = parse(PLAN).expect("plan should parse");
        let Declaration::Plan(plan) = &document.declaration else {
            panic!("expected a plan");
        };
        assert_eq!(plan.base, "sales-analysis");
        assert_eq!(plan.additions().count(), 2);
        assert_eq!(plan.items.len(), 5);

        let aliases: Vec<&str> = plan.additions().map(|add| add.alias.as_str()).collect();
        assert_eq!(aliases, vec!["corr", "scatter"]);
    }

    #[test]
    fn parses_types_permissions_and_resources() {
        let document = parse(
            r#"
air 0.1;

workspace "typed" {
    type csv::Row structural {
        label: String;
        value: Float;
        comment?: String = "n/a";
        score: Option<Float>;
    }
    permission file read "data/";
    permission network out;
    resource cpu = 200 %;
    resource memory = 512 MB;
}
"#,
        )
        .expect("workspace should parse");
        let Declaration::Workspace(workspace) = &document.declaration else {
            panic!("expected a workspace");
        };

        let type_decl = workspace
            .items
            .iter()
            .find_map(|item| match item {
                WorkspaceItem::Type(type_decl) => Some(type_decl),
                _ => None,
            })
            .unwrap();
        assert!(type_decl.structural);
        assert_eq!(type_decl.name.to_string(), "csv::Row");
        assert_eq!(type_decl.fields.len(), 4);
        assert!(type_decl.fields[2].optional);
        assert_eq!(
            type_decl.fields[2].default,
            Some(Literal::String("n/a".to_string()))
        );
        assert_eq!(
            type_decl.fields[3].ty,
            TypeRef::Option(Box::new(TypeRef::Named(QualifiedName::new(vec![
                "Float".to_string()
            ]))))
        );

        let permissions: Vec<&Permission> = workspace
            .items
            .iter()
            .filter_map(|item| match item {
                WorkspaceItem::Permission(permission) => Some(permission),
                _ => None,
            })
            .collect();
        assert_eq!(
            permissions[0],
            &Permission::File(FilePermission {
                access: FileAccess::Read,
                scope: Some("data/".to_string()),
            })
        );
        assert_eq!(
            permissions[1],
            &Permission::Network(NetworkPermission {
                direction: NetDirection::Out,
                destination: None,
            })
        );

        let resources: Vec<&Resource> = workspace
            .items
            .iter()
            .filter_map(|item| match item {
                WorkspaceItem::Resource(resource) => Some(resource),
                _ => None,
            })
            .collect();
        assert_eq!(resources[0].name, ResourceName::Cpu);
        assert_eq!(resources[0].amount, Number::Int(200));
        assert_eq!(resources[0].unit, Some(Unit::Percent));
        assert_eq!(resources[1].amount, Number::Int(512));
        assert_eq!(resources[1].unit, Some(Unit::Megabytes));
    }

    #[test]
    fn parses_gates_contracts_and_passing() {
        let document = parse(
            r#"
air 0.1;

workspace "gated" {
    capability csv.reader as reader {
        source = "in.csv";
        requires reader.rows == 0;
        ensures reader.rows != 1;
    } when reader.has_rows == true

    capability data.viewer as viewer

    connect reader.rows -> viewer.input by streaming
}
"#,
        )
        .expect("workspace should parse");
        let Declaration::Workspace(workspace) = &document.declaration else {
            panic!("expected a workspace");
        };
        let reader = workspace.capabilities().next().unwrap();
        assert_eq!(reader.body.len(), 3);
        assert_eq!(
            reader.body[1],
            BodyItem::Requires(Assertion {
                port: PortRef::new("reader", "rows"),
                comparator: Comparator::Eq,
                value: Literal::Int(0),
            })
        );
        assert_eq!(
            reader.body[2],
            BodyItem::Ensures(Assertion {
                port: PortRef::new("reader", "rows"),
                comparator: Comparator::Ne,
                value: Literal::Int(1),
            })
        );
        assert_eq!(
            reader.gate,
            Some(Assertion {
                port: PortRef::new("reader", "has_rows"),
                comparator: Comparator::Eq,
                value: Literal::Bool(true),
            })
        );

        let connection = workspace
            .items
            .iter()
            .find_map(|item| match item {
                WorkspaceItem::Connect(connection) => Some(connection),
                _ => None,
            })
            .unwrap();
        assert_eq!(connection.passing, Passing::Streaming);
    }

    #[test]
    fn parses_replace_and_migrate() {
        let document = parse(
            r#"
air 0.1;

plan extend "w" {
    replace reader with csv.fast_reader { source = "in.csv"; }
    migrate reader -> reader by re-derive
}
"#,
        )
        .expect("plan should parse");
        let Declaration::Plan(plan) = &document.declaration else {
            panic!("expected a plan");
        };
        let replace = plan
            .items
            .iter()
            .find_map(|item| match item {
                PlanItem::Replace(replace) => Some(replace),
                _ => None,
            })
            .unwrap();
        assert_eq!(replace.alias, "reader");
        assert_eq!(replace.capability.to_string(), "csv.fast_reader");
        assert_eq!(replace.body.len(), 1);

        let migration = plan
            .items
            .iter()
            .find_map(|item| match item {
                PlanItem::Migrate(migration) => Some(migration),
                _ => None,
            })
            .unwrap();
        assert_eq!(migration.from, "reader");
        assert_eq!(migration.to, "reader");
        assert!(migration.by_re_derive);
    }

    #[test]
    fn rejects_a_document_without_a_declaration() {
        assert!(parse("air 0.1;").is_err());
    }

    #[test]
    fn rejects_an_unterminated_string() {
        assert!(parse("air 0.1; workspace \"w\" { capability x as y { a = \"oops } }").is_err());
    }

    #[test]
    fn accepts_an_underscore_after_the_first_letter() {
        parse("air 0.1; workspace \"w\" { capability x as foo_bar }")
            .expect("an underscore is allowed after the first letter");
    }

    #[test]
    fn rejects_an_identifier_that_starts_with_an_underscore() {
        // RFC 0003 §2: an identifier starts with a letter.
        assert!(parse("air 0.1; workspace \"w\" { capability x as _foo }").is_err());
    }

    #[test]
    fn rejects_a_hyphen_outside_re_derive() {
        // RFC 0003 §2: `re-derive` is the only hyphenated token.
        assert!(parse("air 0.1; workspace \"w\" { capability x as foo-bar }").is_err());
    }
}
