#![allow(unused_variables)]
use std::collections::HashMap;

use wasm_encoder::{
    CodeSection, DataSection, EntityType, ExportKind, ExportSection, Function, FunctionSection,
    ImportSection, Instruction, MemorySection, Module, TypeSection, ValType,
};

use crate::syntax::ast;

#[allow(unused)]
const MAIN_FUNCTION_INDEX: u32 = 0;

#[derive(Debug, Clone)]
pub struct VariableInfo {
    pub local_index: u32,
    pub castle_type: ast::Type,
    pub wasm_type: ValType,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlBlock {
    Loop,
    Block,
    If,
    Else,
}

struct CompilerContext {
    module: Module,
    types: TypeSection,
    memory: MemorySection,
    data: DataSection,
    functions: FunctionSection,
    exports: ExportSection,
    imports: ImportSection,
    codes: CodeSection,

    main_instructions: Vec<Instruction<'static>>,
    function_map: HashMap<String, u32>,
    scopes: Vec<HashMap<String, VariableInfo>>,
    next_local_index: u32,
    local_types: Vec<ValType>,
    next_data_offset: u32,
    control_stack: Vec<ControlBlock>,
}

impl CompilerContext {
    fn new() -> Self {
        let mut ctx = Self {
            module: Module::new(),
            types: TypeSection::new(),
            memory: MemorySection::new(),
            data: DataSection::new(),
            functions: FunctionSection::new(),
            exports: ExportSection::new(),
            imports: ImportSection::new(),
            codes: CodeSection::new(),
            main_instructions: Vec::new(),
            function_map: HashMap::new(),
            scopes: vec![HashMap::new()],
            next_local_index: 0,
            local_types: Vec::new(),
            next_data_offset: 0,
            control_stack: Vec::new(),
        };

        ctx.memory.memory(wasm_encoder::MemoryType {
            minimum: 1, // 1 page = 64KB
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        ctx.exports.export("memory", ExportKind::Memory, 0);

        ctx.add_imported_function("core", "print", [ValType::I64], []);
        ctx.add_imported_function("core", "print_string", [ValType::I64], []);
        ctx.add_exported_function("main", [], []);
        ctx
    }

    fn push_control(&mut self, block: ControlBlock) {
        self.control_stack.push(block);
    }

    fn pop_control(&mut self) -> Option<ControlBlock> {
        self.control_stack.pop()
    }

    fn find_loop_depth(&self) -> Result<u32, String> {
        let mut depth = 0;
        for block in self.control_stack.iter().rev() {
            if *block == ControlBlock::Loop {
                return Ok(depth);
            }
            depth += 1;
        }
        Err("continue statement outside of a loop".to_string())
    }

    fn find_break_depth(&self) -> Result<u32, String> {
        let mut depth = 0;
        let mut loop_found = false;
        for block in self.control_stack.iter().rev() {
            if *block == ControlBlock::Loop {
                loop_found = true;
            } else if *block == ControlBlock::Block && loop_found {
                return Ok(depth);
            }
            depth += 1;
        }
        Err("break statement outside of a loop".to_string())
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare_var(
        &mut self,
        name: String,
        castle_type: ast::Type,
    ) -> Result<u32, String> {
        let wasm_type = match &castle_type {
            ast::Type::Primitive(ast::Primitive::Bool) => ValType::I32,
            ast::Type::Primitive(ast::Primitive::String) => ValType::I32,
            _ => ValType::I64,
        };

        let scope = self.scopes.last_mut().ok_or("No active scope")?;
        if scope.contains_key(&name) {
            return Err(format!(
                "Variable '{}' already declared in this scope",
                name
            ));
        }
        let local_index = self.next_local_index;
        self.next_local_index += 1;
        scope.insert(
            name,
            VariableInfo {
                local_index,
                castle_type,
                wasm_type,
            },
        );
        self.local_types.push(wasm_type);
        Ok(local_index)
    }

    fn resolve_var(&self, name: &str) -> Option<&VariableInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }

    fn emit(&mut self, instr: Instruction<'static>) {
        self.main_instructions.push(instr);
    }

    fn build(self) -> Module {
        let CompilerContext {
            mut module,
            types,
            memory,
            data,
            functions,
            exports,
            imports,
            mut codes,
            main_instructions,
            function_map: _,
            scopes: _,
            next_local_index,
            local_types,
            next_data_offset: _,
            control_stack: _,
        } = self;

        let mut local_groups = Vec::new();
        if !local_types.is_empty() {
            let mut current_type = local_types[0];
            let mut count = 1;
            for t in &local_types[1..] {
                if *t == current_type {
                    count += 1;
                } else {
                    local_groups.push((count, current_type));
                    current_type = *t;
                    count = 1;
                }
            }
            local_groups.push((count, current_type));
        }

        let mut main_function = Function::new(local_groups);

        for instr in main_instructions {
            main_function.instruction(&instr);
        }
        main_function.instruction(&Instruction::End);
        codes.function(&main_function);

        module.section(&types);
        module.section(&imports);
        module.section(&functions);
        module.section(&memory);
        module.section(&exports);
        module.section(&codes);
        module.section(&data);
        module
    }

    fn get_function_index(&self, name: &str) -> u32 {
        self.function_map.get(name).copied().unwrap()
    }

    fn add_imported_function<P, R>(&mut self, module_name: &str, name: &str, params: P, results: R)
    where
        P: IntoIterator<Item = ValType>,
        P::IntoIter: ExactSizeIterator,
        R: IntoIterator<Item = ValType>,
        R::IntoIter: ExactSizeIterator,
    {
        self.types.ty().function(params, results);
        let index = self.function_map.len() as u32;
        self.imports
            .import(module_name, name, EntityType::Function(index));
        self.function_map.insert(name.to_string(), index);
    }

    fn add_exported_function<P, R>(&mut self, name: &str, params: P, results: R)
    where
        P: IntoIterator<Item = ValType>,
        P::IntoIter: ExactSizeIterator,
        R: IntoIterator<Item = ValType>,
        R::IntoIter: ExactSizeIterator,
    {
        self.types.ty().function(params, results);
        let index = self.function_map.len() as u32;
        self.functions.function(index);

        self.exports.export(name, ExportKind::Func, index);
        self.function_map.insert(name.to_string(), index);
    }
}

pub fn compile_wasm_module(ast_module: &ast::AstModule) -> Result<Vec<u8>, String> {
    let mut ctx = CompilerContext::new();

    for decl in &ast_module.decls {
        match decl {
            ast::Decl::Stmt(stmt) => compile_stmt(&mut ctx, stmt)?,
            ast::Decl::Directive(token, token1) => todo!(),
            ast::Decl::Import(import_decl) => todo!(),
            ast::Decl::Function(function_decl) => todo!(),
        }
    }

    let wasm_bytes = ctx.build().finish();
    Ok(wasm_bytes)
}

fn compile_stmt(ctx: &mut CompilerContext, stmt: &ast::Stmt) -> Result<(), String> {
    match stmt {
        ast::Stmt::Directive(directive) => todo!(),
        ast::Stmt::ExprStmt(expr) => {
            compile_expr(ctx, expr)?;
        }
        ast::Stmt::Call(call_expr) => {
            for argument in call_expr.arguments.iter() {
                compile_expr(ctx, argument)?;
            }
            let index = ctx.get_function_index(call_expr.callee.source());
            ctx.emit(Instruction::Call(index));
        }
        ast::Stmt::Block(block_stmt) => {
            ctx.push_scope();
            for s in &block_stmt.stmts {
                compile_stmt(ctx, s)?;
            }
            ctx.pop_scope();
        }
        ast::Stmt::VarDecl(var_decl_stmt) => {
            let rhs_type = compile_expr(ctx, &var_decl_stmt.expr)?;
            let final_type = if let Some(explicit_type) = &var_decl_stmt.var_type {
                explicit_type.clone()
            } else {
                rhs_type
            };

            let local_idx = ctx.declare_var(
                var_decl_stmt.name.source().to_string(),
                final_type,
            )?;
            ctx.emit(Instruction::LocalSet(local_idx));
        }
        ast::Stmt::Return(expr) => todo!(),
        ast::Stmt::ForStmt(for_stmt) => match for_stmt {
            ast::ForStmt::ForLoop(block_stmt) => {
                ctx.emit(Instruction::Block(wasm_encoder::BlockType::Empty));
                ctx.push_control(ControlBlock::Block);

                ctx.emit(Instruction::Loop(wasm_encoder::BlockType::Empty));
                ctx.push_control(ControlBlock::Loop);

                ctx.push_scope();
                for s in &block_stmt.stmts {
                    compile_stmt(ctx, s)?;
                }
                ctx.pop_scope();

                ctx.emit(Instruction::Br(0));

                ctx.emit(Instruction::End);
                ctx.pop_control();

                ctx.emit(Instruction::End);
                ctx.pop_control();
            }
            ast::ForStmt::ForCond { cond, body } => {
                ctx.emit(Instruction::Block(wasm_encoder::BlockType::Empty));
                ctx.push_control(ControlBlock::Block);

                ctx.emit(Instruction::Loop(wasm_encoder::BlockType::Empty));
                ctx.push_control(ControlBlock::Loop);

                let cond_type = compile_expr(ctx, cond)?;
                if let ast::Type::Primitive(ast::Primitive::Bool) = cond_type {
                    ctx.emit(Instruction::I32Eqz);
                    ctx.emit(Instruction::BrIf(1));

                    ctx.push_scope();
                    for s in &body.stmts {
                        compile_stmt(ctx, s)?;
                    }
                    ctx.pop_scope();

                    ctx.emit(Instruction::Br(0));

                    ctx.emit(Instruction::End);
                    ctx.pop_control();

                    ctx.emit(Instruction::End);
                    ctx.pop_control();
                } else {
                    return Err("For loop condition must evaluate to a boolean".to_string());
                }
            }
            ast::ForStmt::ForEach(_) => todo!(),
        },
        ast::Stmt::ForEach(for_each_stmt) => todo!(),
        ast::Stmt::Break(_) => {
            let depth = ctx.find_break_depth()?;
            ctx.emit(Instruction::Br(depth));
        }
        ast::Stmt::Continue(_) => {
            let depth = ctx.find_loop_depth()?;
            ctx.emit(Instruction::Br(depth));
        }
        ast::Stmt::IfStmt(if_stmt) => match if_stmt {
            ast::IfStmt::If { cond, true_body } => {
                let cond_type = compile_expr(ctx, cond)?;
                if let ast::Type::Primitive(ast::Primitive::Bool) = cond_type {
                    ctx.emit(Instruction::If(wasm_encoder::BlockType::Empty));
                    ctx.push_control(ControlBlock::If);

                    ctx.push_scope();
                    for s in &true_body.stmts {
                        compile_stmt(ctx, s)?;
                    }
                    ctx.pop_scope();

                    ctx.emit(Instruction::End);
                    ctx.pop_control();
                } else {
                    return Err("If condition must evaluate to a boolean".to_string());
                }
            }
            ast::IfStmt::IfElse { cond, true_body, false_body } => {
                let cond_type = compile_expr(ctx, cond)?;
                if let ast::Type::Primitive(ast::Primitive::Bool) = cond_type {
                    ctx.emit(Instruction::If(wasm_encoder::BlockType::Empty));
                    ctx.push_control(ControlBlock::If);

                    ctx.push_scope();
                    for s in &true_body.stmts {
                        compile_stmt(ctx, s)?;
                    }
                    ctx.pop_scope();

                    ctx.emit(Instruction::Else);
                    ctx.push_scope();
                    for s in &false_body.stmts {
                        compile_stmt(ctx, s)?;
                    }
                    ctx.pop_scope();

                    ctx.emit(Instruction::End);
                    ctx.pop_control();
                } else {
                    return Err("If condition must evaluate to a boolean".to_string());
                }
            }
        },
    }
    Ok(())
}

fn compile_expr(ctx: &mut CompilerContext, argument: &ast::Expr) -> Result<ast::Type, String> {
    match argument {
        ast::Expr::Identifier(identifier) => {
            let name = identifier.token.source();
            let (local_index, castle_type) = {
                let info = ctx
                    .resolve_var(name)
                    .ok_or_else(|| format!("Undeclared variable: {}", name))?;
                (info.local_index, info.castle_type.clone())
            };
            ctx.emit(Instruction::LocalGet(local_index));
            Ok(castle_type)
        }
        ast::Expr::String(string_literal) => {
            let src = string_literal.token.unescape();
            let bytes = src.as_bytes();
            let len = bytes.len() as u32;

            let mut payload = Vec::with_capacity(4 + bytes.len());
            payload.extend_from_slice(&len.to_le_bytes());
            payload.extend_from_slice(bytes);

            ctx.data.active(
                0,
                &wasm_encoder::ConstExpr::i32_const(ctx.next_data_offset as i32),
                payload,
            );
            ctx.emit(Instruction::I64Const(ctx.next_data_offset as i64));

            ctx.next_data_offset += 4 + len;
            Ok(ast::Type::Primitive(ast::Primitive::String))
        }
        ast::Expr::Integer(integer_literal) => match integer_literal.kind {
            ast::IntegerKind::Int(i) => {
                ctx.emit(Instruction::I64Const(i as _));
                Ok(ast::Type::Primitive(ast::Primitive::Int64))
            }
            ast::IntegerKind::Int64(_) => todo!(),
            ast::IntegerKind::UInt(_) => todo!(),
            ast::IntegerKind::UInt64(_) => todo!(),
        },
        ast::Expr::Bool(bool_literal) => {
            let val = if bool_literal.value { 1 } else { 0 };
            ctx.emit(Instruction::I32Const(val));
            Ok(ast::Type::Primitive(ast::Primitive::Bool))
        }
        ast::Expr::Array(array_expr) => todo!(),
        ast::Expr::Call(call_expr) => todo!(),
        ast::Expr::Index(index_expr) => todo!(),
        ast::Expr::Member(member_expr) => todo!(),
        ast::Expr::MethodCall(method_call_expr) => todo!(),
        ast::Expr::NamespaceAccess(namespace_access_expr) => todo!(),
        ast::Expr::Binary(binary_expr) => {
            let left_type = compile_expr(ctx, &binary_expr.left)?;
            let right_type = compile_expr(ctx, &binary_expr.right)?;

            let (instr, ret_type) = match &left_type {
                ast::Type::Primitive(prim) => match (prim, &binary_expr.op) {
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Add) => {
                        (Instruction::I64Add, left_type.clone())
                    }
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Sub) => {
                        (Instruction::I64Sub, left_type.clone())
                    }
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Mul) => {
                        (Instruction::I64Mul, left_type.clone())
                    }
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Div) => {
                        (Instruction::I64DivS, left_type.clone())
                    }
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Mod) => {
                        (Instruction::I64RemS, left_type.clone())
                    }

                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Add) => {
                        (Instruction::I64Add, left_type.clone())
                    }
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Sub) => {
                        (Instruction::I64Sub, left_type.clone())
                    }
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Mul) => {
                        (Instruction::I64Mul, left_type.clone())
                    }
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Div) => {
                        (Instruction::I64DivU, left_type.clone())
                    }
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Mod) => {
                        (Instruction::I64RemU, left_type.clone())
                    }

                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Eq) => (Instruction::I64Eq, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::NotEq) => (Instruction::I64Ne, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Lt) => (Instruction::I64LtS, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::LtEq) => (Instruction::I64LeS, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::Gt) => (Instruction::I64GtS, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::Int | ast::Primitive::Int64, ast::Op::GtEq) => (Instruction::I64GeS, ast::Type::Primitive(ast::Primitive::Bool)),

                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Eq) => (Instruction::I64Eq, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::NotEq) => (Instruction::I64Ne, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Lt) => (Instruction::I64LtU, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::LtEq) => (Instruction::I64LeU, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::Gt) => (Instruction::I64GtU, ast::Type::Primitive(ast::Primitive::Bool)),
                    (ast::Primitive::UInt | ast::Primitive::UInt64, ast::Op::GtEq) => (Instruction::I64GeU, ast::Type::Primitive(ast::Primitive::Bool)),

                    _ => {
                        return Err(format!(
                            "Unsupported binary operation {:?} for type {:?}",
                            binary_expr.op, left_type
                        ));
                    }
                },
                _ => {
                    return Err(format!(
                        "Cannot perform binary operation on type {:?}",
                        left_type
                    ));
                }
            };

            ctx.emit(instr);
            Ok(ret_type)
        }
        ast::Expr::Unary(unary_expr) => todo!(),
        ast::Expr::Assign(assign_expr) => {
            let rhs_type = compile_expr(ctx, &assign_expr.right)?;
            if let ast::Expr::Identifier(ident) = &*assign_expr.left {
                let name = ident.token.source();
                let (local_index, castle_type) = {
                    let info = ctx
                        .resolve_var(name)
                        .ok_or_else(|| format!("Undeclared variable: {}", name))?;
                    (info.local_index, info.castle_type.clone())
                };
                ctx.emit(Instruction::LocalSet(local_index));
                Ok(castle_type)
            } else {
                Err("Assignment to non-identifier not yet supported".to_string())
            }
        }
    }
}
