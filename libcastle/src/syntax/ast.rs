//! Abstract Syntax Tree (AST) definitions for the Castle language.
//!
//! This module contains all the data structures representing the parsed source code,
//! including declarations, statements, expressions, and types.

use std::fmt;

use lex_just_parse::lexer::*;

/// Represents the fundamental built-in data types in Castle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Int,
    Int64,
    UInt,
    UInt64,
    String,
    Bool,
}

/// Represents a type in Castle, which can be void, a primitive, or an array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Void,
    Primitive(Primitive),
    Array(Primitive),
}

/// Represents a complete Castle module (typically a single file).
#[derive(Debug, Clone)]
pub struct AstModule {
    pub name: String,
    pub decls: Vec<Decl>,
}

/// Represents top-level declarations in a Castle module.
#[derive(Debug, Clone)]
pub enum Decl {
    Directive(Token, Token),
    Import(ImportDecl),
    Function(FunctionDecl),
    Stmt(Stmt),
}

#[derive(Debug, Clone)]
pub enum Directive {
    Name(Token),
}

/// Represents executable statements within a function or block.
#[derive(Debug, Clone)]
pub enum Stmt {
    Directive(Directive),
    ExprStmt(Expr),
    Call(CallExpr),
    Block(BlockStmt),
    VarDecl(VarDeclStmt),
    Return(Option<Expr>),
    ForStmt(ForStmt),
    ForEach(ForEachStmt),
    IfStmt(IfStmt),
    Break(Loc),
    Continue(Loc),
}

impl Stmt {
    pub fn loc(&self) -> Loc {
        match self {
            Stmt::ExprStmt(expr_stmt) => expr_stmt.loc(),
            Stmt::Call(call_expr) => call_expr.loc,
            Stmt::Block(block_stmt) => block_stmt.loc,
            Stmt::VarDecl(var_decl) => var_decl.name.loc,
            Stmt::Return(ret) => ret.as_ref().map_or(Loc::default(), |e| e.loc()),
            Stmt::ForStmt(for_stmt) => for_stmt.loc(),
            Stmt::ForEach(for_each_stmt) => for_each_stmt.loc(),
            Stmt::IfStmt(if_stmt) => if_stmt.loc(),
            Stmt::Break(loc) => *loc,
            Stmt::Continue(loc) => *loc,
            Self::Directive(Directive::Name(t)) => t.loc,
        }
    }
}

/// Represents an import declaration (e.g., `import std::io`).
#[derive(Debug, Clone)]
pub struct ImportDecl {
    pub module_path: Vec<Token>,
    pub module_name: Token,
}

#[derive(Debug, Clone)]
pub struct FunctionParameter {
    pub name: Token,
    pub param_type: Type,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: Token,
}

#[derive(Debug, Clone)]
pub struct FunctionSignature {
    pub name: Token,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Type,
}

/// Represents a function declaration, including its signature and body.
#[derive(Debug, Clone)]
pub struct FunctionDecl {
    pub is_rec: bool,
    pub signature: FunctionSignature,
    pub body: BlockStmt,
}

#[derive(Debug, Clone)]
pub struct BlockStmt {
    pub loc: Loc,
    pub stmts: Vec<Stmt>,
}
impl BlockStmt {
    pub fn new(loc: Loc) -> Self {
        Self {
            loc,
            stmts: Vec::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.stmts.is_empty()
    }
}

#[derive(Debug, Clone)]
pub enum IfStmt {
    If {
        cond: Expr,
        true_body: BlockStmt,
    },
    IfElse {
        cond: Expr,
        true_body: BlockStmt,
        false_body: BlockStmt,
    },
}

impl IfStmt {
    pub fn loc(&self) -> Loc {
        match self {
            IfStmt::If { cond, .. } => cond.loc(),
            IfStmt::IfElse { cond, .. } => cond.loc(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ForStmt {
    ForLoop(BlockStmt),
    ForCond { cond: Expr, body: BlockStmt },
    ForEach(ForEachStmt),
}

impl ForStmt {
    pub fn loc(&self) -> Loc {
        match self {
            ForStmt::ForLoop(block_stmt) => block_stmt.loc,
            ForStmt::ForCond { cond, .. } => cond.loc(),
            ForStmt::ForEach(stmt) => stmt.loc(),
        }
    }
}

#[allow(unused)]
#[derive(Debug, Clone)]
pub struct ForEachStmt {
    pub var_name: Token,
    pub iter_expr: Expr,
    pub body: BlockStmt,
}

impl ForEachStmt {
    pub fn loc(&self) -> Loc {
        self.var_name.loc
    }
}

#[derive(Debug, Clone)]
pub struct VarDeclStmt {
    pub name: Token,
    pub var_type: Option<Type>,
    pub expr: Expr,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Identifier(Identifier),
    String(StringLiteral),
    Integer(IntegerLiteral),
    Bool(BoolLiteral),
    Array(ArrayExpr),
    Call(CallExpr),
    Index(IndexExpr),
    Member(MemberExpr),
    MethodCall(MethodCallExpr),
    NamespaceAccess(NamespaceAccessExpr),
    Binary(BinaryExpr),
    Unary(UnaryExpr),
    Assign(AssignExpr),
}

impl Expr {
    pub fn loc(&self) -> Loc {
        match self {
            Expr::Identifier(identifier) => identifier.token.loc,
            Expr::String(string_literal) => string_literal.token.loc,
            Expr::Integer(integer_literal) => integer_literal.loc,
            Expr::Bool(bool_literal) => bool_literal.loc,
            Expr::Array(new_array_expr) => new_array_expr.loc,
            Expr::Call(call_expr) => call_expr.loc,
            Expr::Index(index_expr) => index_expr.loc,
            Expr::MethodCall(function_call) => function_call.function.loc,
            Expr::Member(member_expr) => member_expr.property.loc,
            Expr::NamespaceAccess(namespace_access_expr) => namespace_access_expr.name.loc,
            Expr::Binary(binary_expr) => binary_expr.right.loc(),
            Expr::Unary(unary_expr) => unary_expr.right.loc(),
            Expr::Assign(assign_expr) => assign_expr.right.loc(),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Expr::Identifier(..) => "identifier",
            Expr::String(_) => "string literal",
            Expr::Integer(..) => "integer literal",
            Expr::Bool(..) => "bool literal",
            Expr::Array(_) => "array",
            Expr::Call(_) => "call",
            Expr::Index(_) => "index",
            Expr::MethodCall(_) => "Function call",
            Expr::Member(_) => "member",
            Expr::NamespaceAccess(_) => "namespace access",
            Expr::Binary(_) => "binary",
            Expr::Unary(_) => "unary",
            Expr::Assign(_) => "assign",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Identifier {
    pub token: Token,
}

#[derive(Debug, Clone)]
pub struct StringLiteral {
    pub token: Token,
}

#[derive(Debug, Clone)]
pub struct BoolLiteral {
    pub loc: Loc,
    pub value: bool,
}

#[derive(Debug, Clone)]
pub struct IntegerLiteral {
    pub loc: Loc,
    pub kind: IntegerKind,
}

#[derive(Debug, Clone)]
pub enum IntegerKind {
    Int(i32),
    Int64(i64),
    UInt(u32),
    UInt64(u64),
}

impl fmt::Display for IntegerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IntegerKind::Int(i) => write!(f, "{i}"),
            IntegerKind::Int64(i) => write!(f, "{i}"),
            IntegerKind::UInt(i) => write!(f, "{i}"),
            IntegerKind::UInt64(i) => write!(f, "{i}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArrayExpr {
    pub loc: Loc,
    pub elements: Vec<Expr>,
}

// object.function(<arguments>)
#[derive(Debug, Clone)]
pub struct MethodCallExpr {
    pub object: Box<Expr>,
    pub function: Token,
    pub arguments: Vec<Expr>,
}

#[derive(Debug, Clone)]
pub struct CallExpr {
    pub loc: Loc,
    // pub callee: Box<Expr>,
    pub callee: Token,
    pub arguments: Vec<Expr>,
}

#[derive(Debug, Clone)]
pub struct IndexExpr {
    pub loc: Loc,
    pub array: Box<Expr>,
    pub index: Box<Expr>,
}

// object.property
#[derive(Debug, Clone)]
pub struct MemberExpr {
    pub object: Box<Expr>,
    pub property: Token,
}

// name::target
#[derive(Debug, Clone)]
pub struct NamespaceAccessExpr {
    pub name: Token,
    pub target: Token,
}

#[derive(Debug, Clone)]
pub struct AssignExpr {
    pub left: Box<Expr>,
    pub assign_kind: AssignKind,
    pub right: Box<Expr>,
}

#[derive(Debug, Clone)]
pub struct BinaryExpr {
    pub left: Box<Expr>,
    pub op: Op,
    pub right: Box<Expr>,
}

#[derive(Debug, Clone)]
pub struct UnaryExpr {
    pub op: Op,
    pub right: Box<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Eq,
    Neg,
    Not,
    NotEq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignKind {
    Default,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(PartialEq, PartialOrd)]
pub enum Precedence {
    Lowest,
    Assignment,

    LogicalOr,
    LogicalAnd,
    Equality,

    Comparison,
    BitwiseOr,
    BitwiseXor,
    BitwiseAnd,
    BitShift,

    BitWiseNotLogicalNot,

    AddSub,
    MulDivMod,
    Neg,

    Call,
    Member,
    Index,
}

pub fn token_to_precedence(token: &Token) -> Precedence {
    match token.kind {
        TokenKind::Dot => Precedence::Member,
        TokenKind::DoubleColon => Precedence::Member,
        TokenKind::OpenParen => Precedence::Call,
        TokenKind::OpenBracket => Precedence::Index,
        TokenKind::Plus | TokenKind::Minus => Precedence::AddSub,
        TokenKind::Asterisk | TokenKind::Slash | TokenKind::Mod => Precedence::MulDivMod,
        t if t.is_assign_kind() => Precedence::Assignment,
        TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq => Precedence::Comparison,
        TokenKind::EqEq | TokenKind::NotEq => Precedence::Equality,
        _ => Precedence::Lowest,
    }
}
