//! Recursive descent parser for the Castle language.
//!
//! This module is responsible for taking a token stream from `lex_just_parse`
//! and constructing an Abstract Syntax Tree (AST) defined in `ast.rs`.

use anyhow::Result;
use anyhow::anyhow;
use std::fs;
use std::path::PathBuf;

use lex_just_parse::lexer::Lexer;
use lex_just_parse::lexer::TokenKind;
use lex_just_parse::parser::*;
use lex_just_parse::try_parse;

use crate::syntax::ast::{
    ArrayExpr, AssignExpr, AssignKind, AstModule, BinaryExpr, BlockStmt, BoolLiteral, CallExpr,
    Decl, Directive, Expr, ForEachStmt, ForStmt, FunctionDecl, FunctionParameter,
    FunctionSignature, Identifier, IfStmt, ImportDecl, IndexExpr, IntegerKind, IntegerLiteral,
    MemberExpr, MethodCallExpr, Op, Precedence, Primitive, Stmt, StringLiteral, Type, UnaryExpr,
    VarDeclStmt, token_to_precedence,
};

/// High-level entry point for parsing Castle source code from a file.
pub struct ModuleParser();

impl ModuleParser {
    pub fn run(file_path: PathBuf) -> Result<AstModule> {
        let name = file_path.with_extension("").to_string_lossy().to_string();
        let source = fs::read_to_string(&file_path).unwrap_or_else(|e| {
            panic!(
                "fs::read_to_string failed on {}: {}",
                file_path.display(),
                e
            )
        });
        let mut lex = Lexer::new(source.as_str()).with_keywords(&[
            "fn", "var", "import", "if", "else", "for", "return", "in", "true", "false", "break",
            "continue", "foreach", "rec",
        ]);
        match parse_file(name.clone(), &mut lex).success() {
            Ok(ast) => Ok(ast),
            Err((last_lex, e)) => Err(anyhow!(
                "{}:{}: Syntax Error {}",
                name,
                last_lex.peek().loc,
                e
            )),
        }
    }
}

#[derive(Debug)]
pub struct ParserError(pub String);

impl std::fmt::Display for ParserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Main parser loop that consumes top-level declarations to build an `AstModule`.
pub fn parse_file<'lex>(name: String, mut lex: RefLexer) -> Parser<AstModule, ParserError> {
    let mut m = AstModule {
        name,
        decls: Vec::new(),
    };
    loop {
        if lex.peek().is_eof() {
            lex.next();
            break;
        }
        let (l, decl) = try_parse!(parse_decl(lex));
        lex = l;
        m.decls.push(decl);
    }
    Parser::Success(lex, m)
}

fn parse_decl<'lex>(lex: RefLexer) -> Parser<Decl, ParserError> {
    let token = lex.peek();
    match token.kind {
        TokenKind::Keyword if token.source() == "fn" => {
            lex.next();
            let mut is_rec = false;
            if lex.peek().kind == TokenKind::Keyword && lex.peek().source() == "rec" {
                is_rec = true;
                lex.next();
            }
            let (lex, f) = try_parse!(parse_fn(lex, is_rec));
            Parser::Success(lex, Decl::Function(f))
        }
        TokenKind::Directive => {
            let token = lex.next();
            let ntoken = lex.next();
            Parser::Success(lex, Decl::Directive(token, ntoken))
        }
        TokenKind::Keyword if token.source() == "import" => {
            lex.next();
            let (lex, i) = try_parse!(parse_import_decl(lex));
            Parser::Success(lex, Decl::Import(i))
        }
        _ => {
            let (lex, stmt) = try_parse!(parse_stmt(lex));
            Parser::Success(lex, Decl::Stmt(stmt))
        }
    }
}

fn parse_import_decl<'lex>(lex: RefLexer) -> Parser<ImportDecl, ParserError> {
    let mut module_path = Vec::new();
    let mut lex = lex;
    loop {
        let (l, ident) = try_parse!(parse_identifier(lex));
        lex = l;
        module_path.push(ident.token);

        let p_kind = lex.peek().kind;
        if p_kind == TokenKind::Slash {
            lex.next();
        } else {
            break;
        }
    }

    let ptoken = lex.peek();
    if ptoken.kind == TokenKind::SemiColon {
        lex.next();
    }

    let module_name = module_path.pop().unwrap();
    Parser::Success(
        lex,
        ImportDecl {
            module_path,
            module_name,
        },
    )
}

fn parse_fn_signature<'lex>(lex: RefLexer) -> Parser<FunctionSignature, ParserError> {
    let (lex, ident) = try_parse!(parse_identifier(lex));
    let (lex, parameters) = try_parse!(parse_parameter(lex));

    let mut return_type = Type::Void;
    let mut lex = lex;
    if lex.peek().kind != TokenKind::OpenCurly {
        let (l, typ) = try_parse!(parse_type(lex));
        lex = l;
        return_type = typ;
    }

    let sig = FunctionSignature {
        name: ident.token,
        parameters,
        return_type,
    };
    Parser::Success(lex, sig)
}

fn parse_fn<'lex>(lex: RefLexer, is_rec: bool) -> Parser<FunctionDecl, ParserError> {
    let (lex, signature) = try_parse!(parse_fn_signature(lex));
    let (lex, body) = try_parse!(parse_block_stmt(lex));

    let function_decl = FunctionDecl { is_rec, signature, body };
    Parser::Success(lex, function_decl)
}

fn parse_block_stmt<'lex>(mut lex: RefLexer) -> Parser<BlockStmt, ParserError> {
    let token = lex.next();
    let mut block = BlockStmt::new(token.loc);
    if token.kind != TokenKind::OpenCurly {
        return Parser::Fail(
            lex,
            ParserError(format!("expected OpenCurly, found {:?}", token.kind)),
        );
    }
    loop {
        let token = lex.peek();
        if token.kind == TokenKind::CloseCurly {
            lex.next();
            break;
        }
        let (l, stmt) = try_parse!(parse_stmt(lex));
        lex = l;
        block.stmts.push(stmt);
    }
    Parser::Success(lex, block)
}

fn parse_stmt<'lex>(lex: RefLexer) -> Parser<Stmt, ParserError> {
    let ptoken = lex.peek();
    match ptoken.kind {
        TokenKind::Identifier => {
            let (lex, ident) = try_parse!(parse_identifier(lex));
            let peek = lex.peek();
            match peek.kind {
                TokenKind::OpenParen => {
                    let loc = peek.loc;
                    let (lex, arguments) = try_parse!(parse_arguments(lex));
                    if lex.peek().kind == TokenKind::SemiColon {
                        lex.next();
                    }
                    return Parser::Success(
                        lex,
                        Stmt::Call(CallExpr {
                            loc,
                            callee: ident.token,
                            arguments,
                        }),
                    );
                }
                // TokenKind::Identifier => {
                //     // e.g. `int x = 5`
                //     let typ = Type {
                //         base: ident.token.clone(),
                //         modifier: TypeModifier::None,
                //     };
                //     let (lex, name) = try_parse!(parse_identifier(lex));
                //     let (lex, _) = try_parse!(expect(lex, TokenKind::Eq));
                //     let (lex, expr) = try_parse!(parse_expr(lex));
                //     if lex.peek().kind == TokenKind::SemiColon {
                //         lex.next();
                //     }
                //     return Parser::Success(
                //         lex,
                //         Stmt::VarDecl(VarDeclStmt {
                //             name: name.token,
                //             typ: Some(typ),
                //             expr,
                //         }),
                //     );
                // }
                // TokenKind::OpenBracket => {
                //     lex.next(); // consume `[`
                //     if lex.peek().kind == TokenKind::CloseBracket {
                //         lex.next(); // consume `]`
                //         // e.g. `int[] x = 5`
                //         let typ = Type {
                //             base: ident.token.clone(),
                //             modifier: TypeModifier::Array,
                //         };
                //         let (lex, name) = try_parse!(parse_identifier(lex));
                //         let (lex, _) = try_parse!(expect(lex, TokenKind::Eq));
                //         let (lex, expr) = try_parse!(parse_expr(lex));
                //         if lex.peek().kind == TokenKind::SemiColon {
                //             lex.next();
                //         }
                //         return Parser::Success(
                //             lex,
                //             Stmt::VarDecl(VarDeclStmt {
                //                 name: name.token,
                //                 typ: Some(typ),
                //                 expr,
                //             }),
                //         );
                //     } else {
                //         // e.g. `arr[1] = 5`
                //         let loc = ident.token.loc;
                //         let (lex, index) = try_parse!(parse_expr(lex));
                //         let (lex, _) = try_parse!(expect(lex, TokenKind::CloseBracket));
                //         let mut left = Expr::Index(IndexExpr {
                //             loc,
                //             array: Box::new(Expr::Identifier(ident)),
                //             index: Box::new(index),
                //         });

                //         let mut end_lex = lex;
                //         loop {
                //             let p = token_to_precedence(end_lex.peek());
                //             if Precedence::Lowest >= p {
                //                 break;
                //             }
                //             let (l, next_left) = try_parse!(parse_infix(end_lex, left));
                //             end_lex = l;
                //             left = next_left;
                //         }
                //         if end_lex.peek().kind == TokenKind::SemiColon {
                //             end_lex.next();
                //         }
                //         return Parser::Success(end_lex, Stmt::ExprStmt(ExprStmt { expr: left }));
                //     }
                // }
                _ => {
                    // e.g. `arr = 5` or `arr.foo()`
                    let mut left = Expr::Identifier(ident);
                    let mut end_lex = lex;
                    loop {
                        let p = token_to_precedence(end_lex.peek());
                        if Precedence::Lowest >= p {
                            break;
                        }
                        let (l, next_left) = try_parse!(parse_infix(end_lex, left));
                        end_lex = l;
                        left = next_left;
                    }
                    if end_lex.peek().kind == TokenKind::SemiColon {
                        end_lex.next();
                    }
                    return Parser::Success(end_lex, Stmt::ExprStmt(left));
                }
            }
        }
        TokenKind::Keyword if ptoken.source() == "var" => {
            lex.next();
            let (lex, ident) = try_parse!(parse_identifier(lex));

            let mut var_type = None;
            let mut lex = lex;
            if lex.peek().kind != TokenKind::Eq {
                let (l, typ) = try_parse!(parse_type(lex));
                lex = l;
                var_type = Some(typ);
            }

            let token = lex.next();
            if token.kind != TokenKind::Eq {
                return Parser::Fail(
                    lex,
                    ParserError(format!("expected Eq, found {:?}", token.kind)),
                );
            }

            let (lex, expr) = try_parse!(parse_expr(lex));

            let stmt = Stmt::VarDecl(VarDeclStmt {
                name: ident.token,
                var_type,
                expr,
            });
            if lex.peek().kind == TokenKind::SemiColon {
                lex.next();
            }
            Parser::Success(lex, stmt)
        }
        TokenKind::OpenCurly => {
            let (lex, body) = try_parse!(parse_block_stmt(lex));
            Parser::Success(lex, Stmt::Block(body))
        }
        TokenKind::Keyword if ptoken.source() == "if" => {
            lex.next();
            let (lex, cond) = try_parse!(parse_expr(lex));
            let (mut lex, true_body) = try_parse!(parse_block_stmt(lex));
            let peek = lex.peek();
            let stmt = if peek.kind == TokenKind::Keyword && peek.source() == "else" {
                lex.next();

                // Handle `else if` transparently by parsing a single `if` statement wrapped in a block
                let peek = lex.peek();
                let (l, false_body) = if peek.kind == TokenKind::Keyword && peek.source() == "else"
                {
                    let (l, next_if) = try_parse!(parse_stmt(lex));
                    (
                        l,
                        BlockStmt {
                            loc: next_if.loc(),
                            stmts: vec![next_if],
                        },
                    )
                } else {
                    try_parse!(parse_block_stmt(lex))
                };
                lex = l;

                Stmt::IfStmt(IfStmt::IfElse {
                    cond,
                    true_body,
                    false_body,
                })
            } else {
                Stmt::IfStmt(IfStmt::If { cond, true_body })
            };
            Parser::Success(lex, stmt)
        }
        TokenKind::Keyword if ptoken.source() == "foreach" => {
            lex.next();
            if lex.peek().kind == TokenKind::Identifier {
                let var_name = lex.next();
                let peek = lex.peek();
                if peek.kind == TokenKind::Keyword && peek.source() == "in" {
                    lex.next();
                    let (lex, iter_expr) = try_parse!(parse_expr(lex));
                    let (lex, body) = try_parse!(parse_block_stmt(lex));
                    return Parser::Success(
                        lex,
                        Stmt::ForStmt(ForStmt::ForEach(ForEachStmt {
                            var_name,
                            iter_expr,
                            body,
                        })),
                    );
                }
            }
            return Parser::Fail(
                lex,
                ParserError(format!("Expect Identifier: foreach statments must use this format `foreach x in xs`")),
            );
        }
        TokenKind::Keyword if ptoken.source() == "for" => {
            lex.next();
            if lex.peek().kind == TokenKind::OpenCurly {
                let (lex, body) = try_parse!(parse_block_stmt(lex));
                return Parser::Success(lex, Stmt::ForStmt(ForStmt::ForLoop(body)));
            }
            let (lex, cond) = try_parse!(parse_expr(lex));
            let (lex, body) = try_parse!(parse_block_stmt(lex));
            Parser::Success(lex, Stmt::ForStmt(ForStmt::ForCond { cond, body }))
        }
        TokenKind::Keyword if ptoken.source() == "break" => {
            let token = lex.next();
            if lex.peek().kind == TokenKind::SemiColon {
                lex.next();
            }
            Parser::Success(lex, Stmt::Break(token.loc))
        }
        TokenKind::Keyword if ptoken.source() == "continue" => {
            let token = lex.next();
            if lex.peek().kind == TokenKind::SemiColon {
                lex.next();
            }
            Parser::Success(lex, Stmt::Continue(token.loc))
        }
        TokenKind::Keyword if ptoken.source() == "return" => {
            lex.next();
            // Optional expression
            if matches!(
                lex.peek().kind,
                TokenKind::SemiColon | TokenKind::CloseCurly
            ) {
                if lex.peek().kind == TokenKind::SemiColon {
                    lex.next();
                }
                Parser::Success(lex, Stmt::Return(None))
            } else {
                let (lex, expr) = try_parse!(parse_expr(lex));
                if lex.peek().kind == TokenKind::SemiColon {
                    lex.next();
                }
                Parser::Success(lex, Stmt::Return(Some(expr)))
            }
        }
        TokenKind::Directive => {
            let token = lex.next();
            Parser::Success(lex, Stmt::Directive(Directive::Name(token)))
        }
        _ => {
            let (lex, expr) = try_parse!(parse_expr(lex));
            Parser::Success(lex, Stmt::ExprStmt(expr))
        }
    }
}

fn parse_identifier<'lex>(lex: RefLexer) -> Parser<Identifier, ParserError> {
    let token = lex.next();
    if token.kind != TokenKind::Identifier {
        return Parser::Fail(
            lex,
            ParserError(format!("expected Identifier, found {:?}", token.kind)),
        );
    }
    Parser::Success(lex, Identifier { token })
}

fn expect<'lex>(lex: RefLexer, kind: TokenKind) -> Parser<(), ParserError> {
    let token = lex.next();
    if token.kind != kind {
        return Parser::Fail(
            lex,
            ParserError(format!("expected {:?}, found {:?}", kind, token.kind)),
        );
    }
    Parser::Success(lex, ())
}

fn parse_arguments<'lex>(lex: RefLexer) -> Parser<Vec<Expr>, ParserError> {
    parse_sequence(lex, TokenKind::OpenParen, TokenKind::CloseParen)
}

fn parse_array<'lex>(lex: RefLexer) -> Parser<Vec<Expr>, ParserError> {
    parse_sequence(lex, TokenKind::OpenBracket, TokenKind::CloseBracket)
}

fn parse_sequence<'lex>(
    mut lex: RefLexer,
    start: TokenKind,
    stop: TokenKind,
) -> Parser<Vec<Expr>, ParserError> {
    let mut sequence = Vec::new();
    let token = lex.next();
    if token.kind != start {
        return Parser::Fail(
            lex,
            ParserError(format!("expected {:?}, found {:?}", start, token.kind)),
        );
    }
    loop {
        let token = lex.peek();
        if token.kind == stop {
            lex.next();
            break;
        }
        let (l, expr) = try_parse!(parse_expr(lex));
        lex = l;
        sequence.push(expr);
        if lex.peek().kind == TokenKind::Comma {
            lex.next();
        }
    }
    Parser::Success(lex, sequence)
}

fn parse_parameter<'lex>(mut lex: RefLexer) -> Parser<Vec<FunctionParameter>, ParserError> {
    let mut params = Vec::new();
    let token = lex.next();
    if token.kind != TokenKind::OpenParen {
        return Parser::Fail(
            lex,
            ParserError(format!("expected OpenParen, found {:?}", token.kind)),
        );
    }
    loop {
        let token = lex.peek();
        if token.kind == TokenKind::CloseParen {
            lex.next();
            break;
        }
        let (l, ident) = try_parse!(parse_identifier(lex));
        let (l, param_type) = try_parse!(parse_type(l));
        lex = l;
        params.push(FunctionParameter {
            name: ident.token,
            param_type,
        });
        if lex.peek().kind == TokenKind::Comma {
            lex.next();
        }
    }
    Parser::Success(lex, params)
}

fn parse_type<'lex>(lex: RefLexer) -> Parser<Type, ParserError> {
    let (lex, ident) = try_parse!(parse_identifier(lex));
    let primitive = match ident.token.source() {
        "int" => Primitive::Int,
        "int64" => Primitive::Int64,
        "uint" => Primitive::UInt,
        "uint64" => Primitive::UInt64,
        "string" => Primitive::String,
        "bool" => Primitive::Bool,
        _ => {
            return Parser::Fail(
                lex,
                ParserError(format!("unknown primitive: {}", ident.token.source())),
            );
        }
    };
    let mut res_type = Type::Primitive(primitive);
    let peek = lex.peek();
    if peek.kind == TokenKind::OpenBracket {
        lex.next(); // [
        let peek2_kind = lex.peek().kind;
        if peek2_kind == TokenKind::CloseBracket {
            lex.next(); // ]
            res_type = Type::Array(primitive);
        } else {
            return Parser::Fail(
                lex,
                ParserError(format!("expected CloseBracket, found {:?}", peek2_kind)),
            );
        }
    }
    Parser::Success(lex, res_type)
}

fn parse_expr<'lex>(lex: RefLexer) -> Parser<Expr, ParserError> {
    parse_expr_with_precedence(lex, Precedence::Lowest)
}

fn parse_expr_with_precedence<'lex>(
    mut lex: RefLexer,
    precedence: Precedence,
) -> Parser<Expr, ParserError> {
    let (l, mut left) = try_parse!(parse_prefix(lex));
    lex = l;

    loop {
        let ptoken = lex.peek();
        let p = token_to_precedence(ptoken);
        if precedence >= p {
            break;
        }

        let (l, next_left) = try_parse!(parse_infix(lex, left));
        lex = l;
        left = next_left;
    }

    Parser::Success(lex, left)
}

fn parse_prefix<'lex>(lex: RefLexer) -> Parser<Expr, ParserError> {
    let ptoken = lex.peek();
    match ptoken.kind {
        TokenKind::Int(base) => {
            let token = lex.next();
            let i = match i32::from_str_radix(token.source(), base.radix()) {
                Ok(i) => i,
                Err(e) => return Parser::Fail(lex, ParserError(format!("invalid integer: {}", e))),
            };
            let expr = Expr::Integer(IntegerLiteral {
                loc: token.loc,
                kind: IntegerKind::Int(i),
            });
            Parser::Success(lex, expr)
        }
        TokenKind::Identifier => {
            let token = lex.next();
            let expr = Expr::Identifier(Identifier { token });
            Parser::Success(lex, expr)
        }
        TokenKind::StringLiteral => {
            let token = lex.next();
            let expr = Expr::String(StringLiteral { token });
            Parser::Success(lex, expr)
        }
        TokenKind::Keyword if ptoken.source() == "true" || ptoken.source() == "false" => {
            let token = lex.next();
            let expr = Expr::Bool(BoolLiteral {
                loc: token.loc,
                value: token.source() == "true",
            });
            Parser::Success(lex, expr)
        }
        TokenKind::OpenBracket => {
            let loc = ptoken.loc;
            let (lex, elements) = try_parse!(parse_array(lex));
            Parser::Success(lex, Expr::Array(ArrayExpr { loc, elements }))
        }
        TokenKind::Minus | TokenKind::Bang => {
            let token = lex.next();
            let op = if token.kind == TokenKind::Minus {
                Op::Neg
            } else {
                Op::Not
            };
            let (lex, right) = try_parse!(parse_expr_with_precedence(lex, Precedence::Neg));
            Parser::Success(
                lex,
                Expr::Unary(UnaryExpr {
                    op,
                    right: Box::new(right),
                }),
            )
        }
        _ => {
            let msg = format!("cannot parse expression {}", ptoken);
            return Parser::Fail(lex, ParserError(msg));
        }
    }
}

fn token_to_assign_kind(kind: TokenKind) -> Option<AssignKind> {
    match kind {
        TokenKind::Assign | TokenKind::Eq => Some(AssignKind::Default),
        TokenKind::PlusEq => Some(AssignKind::Add),
        TokenKind::MinusEq => Some(AssignKind::Sub),
        TokenKind::AsteriskEq => Some(AssignKind::Mul),
        TokenKind::SlashEq => Some(AssignKind::Div),
        TokenKind::ModEq => Some(AssignKind::Mod),
        _ => None,
    }
}

fn parse_infix<'lex>(lex: RefLexer, left: Expr) -> Parser<Expr, ParserError> {
    let token = lex.peek().clone();
    match token.kind {
        TokenKind::Plus
        | TokenKind::Minus
        | TokenKind::Asterisk
        | TokenKind::Slash
        | TokenKind::Mod
        | TokenKind::Lt
        | TokenKind::LtEq
        | TokenKind::Gt
        | TokenKind::GtEq
        | TokenKind::EqEq
        | TokenKind::NotEq => {
            lex.next();
            let op = match token.kind {
                TokenKind::Plus => Op::Add,
                TokenKind::Minus => Op::Sub,
                TokenKind::Asterisk => Op::Mul,
                TokenKind::Slash => Op::Div,
                TokenKind::Mod => Op::Mod,
                TokenKind::Lt => Op::Lt,
                TokenKind::LtEq => Op::LtEq,
                TokenKind::Gt => Op::Gt,
                TokenKind::GtEq => Op::GtEq,
                TokenKind::EqEq => Op::Eq,
                TokenKind::NotEq => Op::NotEq,
                _ => unreachable!(),
            };
            let precedence = token_to_precedence(&token);
            let (lex, right) = try_parse!(parse_expr_with_precedence(lex, precedence));
            Parser::Success(
                lex,
                Expr::Binary(BinaryExpr {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                }),
            )
        }
        t if t.is_assign_kind() => {
            lex.next();
            let assign_kind = match token_to_assign_kind(token.kind) {
                Some(k) => k,
                None => {
                    return Parser::Fail(
                        lex,
                        ParserError(format!("invalid assignment: {}", token.source())),
                    );
                }
            };
            let (lex, right) = try_parse!(parse_expr_with_precedence(lex, Precedence::Lowest));
            Parser::Success(
                lex,
                Expr::Assign(AssignExpr {
                    left: Box::new(left),
                    assign_kind,
                    right: Box::new(right),
                }),
            )
        }
        TokenKind::Dot => {
            lex.next();
            let (lex, ident) = try_parse!(parse_identifier(lex));
            Parser::Success(
                lex,
                Expr::Member(MemberExpr {
                    object: Box::new(left),
                    property: ident.token,
                }),
            )
        }
        TokenKind::OpenParen => {
            let (lex, arguments) = try_parse!(parse_arguments(lex));
            if let Expr::Member(mem) = left {
                Parser::Success(
                    lex,
                    Expr::MethodCall(MethodCallExpr {
                        object: mem.object,
                        function: mem.property,
                        arguments,
                    }),
                )
            } else if let Expr::Identifier(ident) = left {
                Parser::Success(
                    lex,
                    Expr::Call(CallExpr {
                        loc: ident.token.loc,
                        callee: ident.token,
                        arguments,
                    }),
                )
            } else {
                todo!("Call on non-identifier/member expression")
            }
        }
        TokenKind::OpenBracket => {
            lex.next();
            let loc = token.loc;
            let (lex, index) = try_parse!(parse_expr(lex));
            let (lex, _) = try_parse!(expect(lex, TokenKind::CloseBracket));
            Parser::Success(
                lex,
                Expr::Index(IndexExpr {
                    loc,
                    array: Box::new(left),
                    index: Box::new(index),
                }),
            )
        }
        _ => todo!("parse_infix: {:?}", token),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lex_just_parse::lexer::Lexer;

    fn parse(source: &str) -> AstModule {
        let mut lex = Lexer::new(source)
            .with_keywords(&["fn", "var", "import", "if", "else", "for", "return", "in"]);
        match parse_file("test".to_string(), &mut lex).success() {
            Ok(ast) => ast,
            Err((_, e)) => panic!("Parse failed: {}", e),
        }
    }

    #[test]
    fn test_var_decl_type() {
        let ast = parse("var x int = 5;");
        if let Decl::Stmt(Stmt::VarDecl(var_decl)) = &ast.decls[0] {
            assert_eq!(var_decl.name.source(), "x");
            match &var_decl.var_type {
                Some(Type::Primitive(primitive)) => {
                    assert_eq!(*primitive, Primitive::Int);
                }
                _ => panic!("Expected explicit var type"),
            }
        } else {
            panic!("Expected VarDeclStmt");
        }
    }

    #[test]
    fn test_var_decl_inferred() {
        let ast = parse("var x = 5;");
        if let Decl::Stmt(Stmt::VarDecl(var_decl)) = &ast.decls[0] {
            assert_eq!(var_decl.name.source(), "x");
            assert!(var_decl.var_type.is_none());
        } else {
            panic!("Expected VarDeclStmt");
        }
    }

    #[test]
    fn test_function_signature_with_types() {
        let ast = parse("fn add(a int, b int[]) string { return \"foo\"; }");
        if let Decl::Function(func) = &ast.decls[0] {
            let sig = &func.signature;
            assert_eq!(sig.name.source(), "add");
            assert_eq!(sig.parameters.len(), 2);
            assert_eq!(sig.parameters[0].name.source(), "a");
            match &sig.parameters[0].param_type {
                Type::Primitive(primitive) => {
                    assert_eq!(*primitive, Primitive::Int);
                }
                _ => panic!("Expected type: int"),
            }
            assert_eq!(sig.parameters[1].name.source(), "b");
            match &sig.parameters[1].param_type {
                Type::Array(primitive) => {
                    assert_eq!(*primitive, Primitive::Int);
                }
                _ => panic!("Expected array type: int[]"),
            }
            match &sig.return_type {
                Type::Primitive(primitive) => {
                    assert_eq!(*primitive, Primitive::String);
                }
                _ => panic!("Expected return type: string"),
            }
        } else {
            panic!("Expected FunctionDecl");
        }
    }

    #[test]
    fn test_function_signature_void() {
        let ast = parse("fn main() { }");
        if let Decl::Function(func) = &ast.decls[0] {
            assert!(matches!(func.signature.return_type, Type::Void));
        } else {
            panic!("Expected FunctionDecl");
        }
    }
}
