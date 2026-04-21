#![allow(unused_variables)]
use std::collections::HashMap;

use wasm_encoder::{
    CodeSection, DataSection, EntityType, ExportKind, ExportSection, Function, FunctionSection,
    ImportSection, Instruction, MemorySection, Module, TypeSection, ValType,
};

use anyhow::Result;
use anyhow::anyhow;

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

#[derive(Debug, Clone)]
pub struct Signature {
    pub param_types: Vec<ast::Type>,
    pub return_type: ast::Type,
    pub wasm_function_index: u32,
}

#[derive(Debug, Default)]
pub struct Registry {
    pub functions: HashMap<String, Vec<Signature>>,
}

struct CompilerContext {
    module: Module,
    types: TypeSection,
    memory: MemorySection,
    data: DataSection,
    functions: FunctionSection,
    exports: ExportSection,
    imports: ImportSection,
    globals: wasm_encoder::GlobalSection,
    codes: CodeSection,

    main_instructions: Vec<Instruction<'static>>,
    scopes: Vec<HashMap<String, VariableInfo>>,
    next_local_index: u32,
    local_types: Vec<ValType>,
    string_storage: HashMap<String, u32>,
    next_data_offset: u32,
    type_count: u32,
    function_count: u32,
    control_stack: Vec<ControlBlock>,
    registry: Registry,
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
            globals: wasm_encoder::GlobalSection::new(),
            codes: CodeSection::new(),
            main_instructions: Vec::new(),
            scopes: vec![HashMap::new()],
            next_local_index: 0,
            local_types: Vec::new(),
            string_storage: HashMap::default(),
            next_data_offset: 0,
            type_count: 0,
            function_count: 0,
            control_stack: Vec::new(),
            registry: Registry::default(),
        };

        ctx.memory.memory(wasm_encoder::MemoryType {
            minimum: 1, // 1 page = 64KB
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        ctx.exports.export("memory", ExportKind::Memory, 0);

        ctx.register_core_function(
            "print",
            "core",
            "print_i32",
            vec![ast::Type::Primitive(ast::Primitive::Int)],
            ast::Type::Void,
        );
        ctx.register_core_function(
            "print",
            "core",
            "print_string",
            vec![ast::Type::Primitive(ast::Primitive::String)],
            ast::Type::Void,
        );
        ctx.register_core_function(
            "print",
            "core",
            "print_bool",
            vec![ast::Type::Primitive(ast::Primitive::Bool)],
            ast::Type::Void,
        );
        ctx
    }

    fn push_control(&mut self, block: ControlBlock) {
        self.control_stack.push(block);
    }

    fn pop_control(&mut self) -> Option<ControlBlock> {
        self.control_stack.pop()
    }

    fn find_loop_depth(&self) -> Result<u32> {
        let mut depth = 0;
        for block in self.control_stack.iter().rev() {
            if *block == ControlBlock::Loop {
                return Ok(depth);
            }
            depth += 1;
        }
        Err(anyhow!("continue statement outside of a loop"))
    }

    fn find_break_depth(&self) -> Result<u32> {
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
        Err(anyhow!("break statement outside of a loop"))
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn allocate_temp_local(&mut self, val_type: ValType) -> u32 {
        let index = self.next_local_index;
        self.next_local_index += 1;
        self.local_types.push(val_type);
        index
    }

    fn declare_var(&mut self, name: String, castle_type: ast::Type) -> Result<u32> {
        let wasm_type = wasm_type(&castle_type);

        let scope = self.scopes.last_mut().ok_or(anyhow!("No active scope"))?;
        if scope.contains_key(&name) {
            return Err(anyhow!(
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

    fn build(mut self) -> Module {
        self.add_exported_function("main", [], []);

        // Define heap_ptr global starting right after static data, aligned to 8 bytes.
        let heap_start = (self.next_data_offset + 7) & !7;
        self.globals.global(
            wasm_encoder::GlobalType {
                val_type: ValType::I32,
                mutable: true,
                shared: false,
            },
            &wasm_encoder::ConstExpr::i32_const(heap_start as i32),
        );

        let CompilerContext {
            mut module,
            types,
            memory,
            data,
            functions,
            exports,
            imports,
            globals,
            mut codes,
            main_instructions,
            scopes: _,
            next_local_index: _,
            local_types,
            string_storage: _,
            next_data_offset: _,
            type_count: _,
            function_count: _,
            control_stack: _,
            registry: _,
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
        module.section(&globals);
        module.section(&exports);
        module.section(&codes);
        module.section(&data);
        module
    }

    #[allow(unused)]
    fn get_function_index(&self, name: &str) -> u32 {
        self.registry.functions.get(name).unwrap()[0].wasm_function_index
    }

    #[allow(unused)]
    fn add_imported_function<P, R>(&mut self, module_name: &str, name: &str, params: P, results: R)
    where
        P: IntoIterator<Item = ValType>,
        P::IntoIter: ExactSizeIterator,
        R: IntoIterator<Item = ValType>,
        R::IntoIter: ExactSizeIterator,
    {
        self.types.ty().function(params, results);
        let type_index = self.type_count;
        self.type_count += 1;

        let index = self.function_count;
        self.function_count += 1;
        self.imports
            .import(module_name, name, EntityType::Function(type_index));
    }

    fn add_exported_function<P, R>(&mut self, name: &str, params: P, results: R)
    where
        P: IntoIterator<Item = ValType>,
        P::IntoIter: ExactSizeIterator,
        R: IntoIterator<Item = ValType>,
        R::IntoIter: ExactSizeIterator,
    {
        self.types.ty().function(params, results);
        let type_index = self.type_count;
        self.type_count += 1;

        let index = self.function_count;
        self.function_count += 1;
        self.functions.function(type_index);

        self.exports.export(name, ExportKind::Func, index);
    }

    fn register_user_function(
        &mut self,
        name: &str,
        param_types: &[ast::FunctionParameter],
        return_type: &ast::Type,
    ) -> Result<()> {
        let wasm_params: Vec<ValType> = param_types
            .iter()
            .map(|p| wasm_type(&p.param_type))
            .collect();
        let wasm_results: Vec<ValType> = match return_type {
            ast::Type::Void => vec![],
            t => vec![wasm_type(t)],
        };

        self.types.ty().function(wasm_params, wasm_results);
        let type_index = self.type_count;
        self.type_count += 1;

        let index = self.function_count;
        self.function_count += 1;
        self.functions.function(type_index);

        let param_types_owned = param_types.iter().map(|p| p.param_type.clone()).collect();
        if let Some(signatures) = self.registry.functions.get(name) {
            for sig in signatures {
                if sig.param_types == param_types_owned {
                    return Err(anyhow!(
                        "Function '{}' already defined with this signature {:?}",
                        name,
                        param_types_owned
                    ));
                }
            }
        }
        self.registry
            .functions
            .entry(name.to_string())
            .or_default()
            .push(Signature {
                param_types: param_types_owned,
                return_type: return_type.clone(),
                wasm_function_index: index,
            });
        Ok(())
    }

    fn register_core_function(
        &mut self,
        castle_name: &str,
        module: &str,
        export_name: &str,
        param_types: Vec<ast::Type>,
        return_type: ast::Type,
    ) {
        let wasm_params: Vec<ValType> = param_types.iter().map(wasm_type).collect();
        let wasm_results: Vec<ValType> = match return_type {
            ast::Type::Void => vec![],
            ref t => vec![wasm_type(t)],
        };

        self.types.ty().function(wasm_params, wasm_results);
        let type_index = self.type_count;
        self.type_count += 1;

        let index = self.function_count;
        self.function_count += 1;
        self.imports
            .import(module, export_name, EntityType::Function(type_index));

        let signature = Signature {
            param_types,
            return_type,
            wasm_function_index: index,
        };

        self.registry
            .functions
            .entry(castle_name.to_string())
            .or_default()
            .push(signature);
    }
}

fn wasm_type(castle_type: &ast::Type) -> ValType {
    match castle_type {
        ast::Type::Primitive(ast::Primitive::Bool) => ValType::I32,
        ast::Type::Primitive(ast::Primitive::String) => ValType::I32, // ptr to
        ast::Type::Primitive(ast::Primitive::Int | ast::Primitive::UInt) => ValType::I32,
        ast::Type::Primitive(ast::Primitive::Int64 | ast::Primitive::UInt64) => ValType::I64,
        ast::Type::Array(_) => ValType::I32,
        t => todo!("Implement wasm_type for {t:?}"),
    }
}

pub fn compile_wasm_module(ast_module: &ast::AstModule) -> Result<Vec<u8>> {
    let mut ctx = CompilerContext::new();

    for decl in &ast_module.decls {
        match decl {
            ast::Decl::Stmt(stmt) => compile_stmt(&mut ctx, stmt)?,
            ast::Decl::Directive(token, token1) => todo!(),
            ast::Decl::Import(import_decl) => todo!(),
            ast::Decl::Function(function_decl) => {
                let stashed_instructions = std::mem::take(&mut ctx.main_instructions);
                let stashed_locals = std::mem::take(&mut ctx.local_types);
                let stashed_scopes = std::mem::take(&mut ctx.scopes);
                let stashed_local_index = ctx.next_local_index;

                ctx.scopes = vec![HashMap::new()];
                ctx.next_local_index = 0;

                for param in &function_decl.signature.parameters {
                    ctx.declare_var(param.name.source().to_string(), param.param_type.clone())?;
                }

                let param_count = ctx.local_types.len();

                if function_decl.is_rec {
                    ctx.register_user_function(
                        function_decl.signature.name.source(),
                        &function_decl.signature.parameters,
                        &function_decl.signature.return_type,
                    )?;
                }

                for stmt in &function_decl.body.stmts {
                    compile_stmt(&mut ctx, stmt)?;
                }

                if !function_decl.is_rec {
                    ctx.register_user_function(
                        function_decl.signature.name.source(),
                        &function_decl.signature.parameters,
                        &function_decl.signature.return_type,
                    )?;
                }

                let body_locals = &ctx.local_types[param_count..];

                let mut local_groups = Vec::new();
                for ty in body_locals {
                    if let Some((count, last_ty)) = local_groups.last_mut() {
                        if last_ty == ty {
                            *count += 1;
                            continue;
                        }
                    }
                    local_groups.push((1, *ty));
                }

                let mut function_body = Function::new(local_groups);
                for instr in std::mem::take(&mut ctx.main_instructions) {
                    function_body.instruction(&instr);
                }
                function_body.instruction(&Instruction::End);
                ctx.codes.function(&function_body);

                ctx.main_instructions = stashed_instructions;
                ctx.local_types = stashed_locals;
                ctx.scopes = stashed_scopes;
                ctx.next_local_index = stashed_local_index;
            }
        }
    }

    let wasm_bytes = ctx.build().finish();
    Ok(wasm_bytes)
}

fn compile_stmt(ctx: &mut CompilerContext, stmt: &ast::Stmt) -> Result<()> {
    match stmt {
        ast::Stmt::Directive(directive) => todo!(),
        ast::Stmt::ExprStmt(expr) => {
            compile_expr(ctx, expr)?;
        }
        ast::Stmt::Call(call_expr) => {
            compile_call(ctx, call_expr)?;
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

            let local_idx = ctx.declare_var(var_decl_stmt.name.source().to_string(), final_type)?;
            ctx.emit(Instruction::LocalSet(local_idx));
        }
        ast::Stmt::Return(expr) => {
            if let Some(e) = expr {
                compile_expr(ctx, e)?;
            }
            ctx.emit(Instruction::Return);
        }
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
                    return Err(anyhow!("For loop condition must evaluate to a boolean"));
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
                    return Err(anyhow!("If condition must evaluate to a boolean"));
                }
            }
            ast::IfStmt::IfElse {
                cond,
                true_body,
                false_body,
            } => {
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
                    return Err(anyhow!("If condition must evaluate to a boolean"));
                }
            }
        },
    }
    Ok(())
}

fn compile_expr(ctx: &mut CompilerContext, argument: &ast::Expr) -> Result<ast::Type> {
    match argument {
        ast::Expr::Identifier(identifier) => {
            let name = identifier.token.source();
            let (local_index, castle_type) = {
                let info = ctx
                    .resolve_var(name)
                    .ok_or_else(|| anyhow!("Undeclared variable: {}", name))?;
                (info.local_index, info.castle_type.clone())
            };
            ctx.emit(Instruction::LocalGet(local_index));
            Ok(castle_type)
        }
        ast::Expr::String(string_literal) => {
            let src = string_literal.token.unescape();
            if let Some(data_offset) = ctx.string_storage.get(&src).copied() {
                ctx.emit(Instruction::I32Const(data_offset as _));
                Ok(ast::Type::Primitive(ast::Primitive::String))
            } else {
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
                ctx.emit(Instruction::I32Const(ctx.next_data_offset as _));

                ctx.next_data_offset += 4 + len;
                Ok(ast::Type::Primitive(ast::Primitive::String))
            }
        }
        ast::Expr::Integer(integer_literal) => match integer_literal.kind {
            ast::IntegerKind::Int(i) => {
                ctx.emit(Instruction::I32Const(i as _));
                Ok(ast::Type::Primitive(ast::Primitive::Int))
            }
            ast::IntegerKind::Int64(_) => todo!(),
            ast::IntegerKind::UInt(i) => {
                ctx.emit(Instruction::I32Const(i as _));
                Ok(ast::Type::Primitive(ast::Primitive::Int))
            }
            ast::IntegerKind::UInt64(_) => todo!(),
        },
        ast::Expr::Bool(bool_literal) => {
            let val = if bool_literal.value { 1 } else { 0 };
            ctx.emit(Instruction::I32Const(val));
            Ok(ast::Type::Primitive(ast::Primitive::Bool))
        }
        ast::Expr::Array(array_expr) => {
            if array_expr.elements.is_empty() {
                return Err(anyhow!("Empty arrays are not supported yet"));
            }

            let size = 4 + array_expr.elements.len() * 4;
            let ptr_local = ctx.allocate_temp_local(ValType::I32);

            ctx.emit(Instruction::GlobalGet(0));
            ctx.emit(Instruction::LocalSet(ptr_local));

            ctx.emit(Instruction::GlobalGet(0));
            ctx.emit(Instruction::I32Const(size as i32));
            ctx.emit(Instruction::I32Add);
            ctx.emit(Instruction::I32Const(7));
            ctx.emit(Instruction::I32Add);
            ctx.emit(Instruction::I32Const(-8));
            ctx.emit(Instruction::I32And);
            ctx.emit(Instruction::GlobalSet(0));

            ctx.emit(Instruction::LocalGet(ptr_local));
            ctx.emit(Instruction::I32Const(array_expr.elements.len() as i32));
            ctx.emit(Instruction::I32Store(wasm_encoder::MemArg {
                offset: 0,
                align: 2,
                memory_index: 0,
            }));

            let mut element_type = None;
            for (i, elem) in array_expr.elements.iter().enumerate() {
                ctx.emit(Instruction::LocalGet(ptr_local));

                let elem_type = compile_expr(ctx, elem)?;
                if let Some(ref t) = element_type {
                    if *t != elem_type {
                        return Err(anyhow!("Array elements must all have the same type"));
                    }
                } else {
                    element_type = Some(elem_type.clone());
                }

                ctx.emit(Instruction::I32Store(wasm_encoder::MemArg {
                    offset: 4 + (i as u64) * 4,
                    align: 2,
                    memory_index: 0,
                }));
            }

            ctx.emit(Instruction::LocalGet(ptr_local));
            let prim_type = match element_type.unwrap() {
                ast::Type::Primitive(p) => p,
                _ => return Err(anyhow!("Arrays of arrays are not supported yet")),
            };
            Ok(ast::Type::Array(prim_type))
        }
        ast::Expr::Call(call_expr) => {
            let ret_type = compile_call(ctx, call_expr)?;
            ret_type.ok_or_else(|| {
                anyhow!(
                    "Function '{}' does not return a value",
                    call_expr.callee.source()
                )
            })
        }
        ast::Expr::Index(index_expr) => {
            let obj_type = compile_expr(ctx, &index_expr.array)?;
            let idx_type = compile_expr(ctx, &index_expr.index)?;
            if idx_type != ast::Type::Primitive(ast::Primitive::Int) {
                return Err(anyhow!("Array index must be an integer"));
            }
            let prim_type = match obj_type {
                ast::Type::Array(p) => p,
                _ => return Err(anyhow!("Cannot index non-array type")),
            };

            // Stack: [base_ptr, index]
            ctx.emit(Instruction::I32Const(4));
            ctx.emit(Instruction::I32Mul);
            ctx.emit(Instruction::I32Const(4));
            ctx.emit(Instruction::I32Add);
            ctx.emit(Instruction::I32Add);

            ctx.emit(Instruction::I32Load(wasm_encoder::MemArg {
                offset: 0,
                align: 2,
                memory_index: 0,
            }));

            Ok(ast::Type::Primitive(prim_type))
        }
        ast::Expr::Member(member_expr) => todo!(),
        ast::Expr::MethodCall(method_call_expr) => todo!(),
        ast::Expr::NamespaceAccess(namespace_access_expr) => todo!(),
        ast::Expr::Binary(binary_expr) => {
            let left_type = compile_expr(ctx, &binary_expr.left)?;
            let right_type = compile_expr(ctx, &binary_expr.right)?;

            let (instr, ret_type) = match (&left_type, &right_type) {
                (ast::Type::Primitive(left), ast::Type::Primitive(right)) if left == right => {
                    match (left, &binary_expr.op) {
                        (ast::Primitive::Int, ast::Op::Add) => {
                            (Instruction::I32Add, left_type.clone())
                        }
                        (ast::Primitive::Int, ast::Op::Sub) => {
                            (Instruction::I32Sub, left_type.clone())
                        }
                        (ast::Primitive::Int, ast::Op::Mul) => {
                            (Instruction::I32Mul, left_type.clone())
                        }
                        (ast::Primitive::Int, ast::Op::Div) => {
                            (Instruction::I32DivS, left_type.clone())
                        }
                        (ast::Primitive::Int, ast::Op::Mod) => {
                            (Instruction::I32RemS, left_type.clone())
                        }
                        (ast::Primitive::UInt, ast::Op::Add) => {
                            (Instruction::I32Add, left_type.clone())
                        }
                        (ast::Primitive::UInt, ast::Op::Sub) => {
                            (Instruction::I32Sub, left_type.clone())
                        }
                        (ast::Primitive::UInt, ast::Op::Mul) => {
                            (Instruction::I32Mul, left_type.clone())
                        }
                        (ast::Primitive::UInt, ast::Op::Div) => {
                            (Instruction::I32DivU, left_type.clone())
                        }
                        (ast::Primitive::UInt, ast::Op::Mod) => {
                            (Instruction::I32RemU, left_type.clone())
                        }
                        (ast::Primitive::Int, ast::Op::Eq) => (
                            Instruction::I32Eq,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::Int, ast::Op::NotEq) => (
                            Instruction::I32Ne,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::Int, ast::Op::Lt) => (
                            Instruction::I32LtS,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::Int, ast::Op::LtEq) => (
                            Instruction::I32LeS,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::Int, ast::Op::Gt) => (
                            Instruction::I32GtS,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::Int, ast::Op::GtEq) => (
                            Instruction::I32GeS,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::Eq) => (
                            Instruction::I32Eq,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::NotEq) => (
                            Instruction::I32Ne,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::Lt) => (
                            Instruction::I32LtU,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::LtEq) => (
                            Instruction::I32LeU,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::Gt) => (
                            Instruction::I32GtU,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        (ast::Primitive::UInt, ast::Op::GtEq) => (
                            Instruction::I32GeU,
                            ast::Type::Primitive(ast::Primitive::Bool),
                        ),
                        _ => {
                            return Err(anyhow!(
                                "Unsupported binary operation {:?} for type {:?}",
                                binary_expr.op,
                                left_type
                            ));
                        }
                    }
                }
                _ => {
                    return Err(anyhow!(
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
                        .ok_or_else(|| anyhow!("Undeclared variable: {}", name))?;
                    (info.local_index, info.castle_type.clone())
                };
                ctx.emit(Instruction::LocalSet(local_index));
                Ok(castle_type)
            } else {
                Err(anyhow!("Assignment to non-identifier not yet supported"))
            }
        }
    }
}

fn compile_call(ctx: &mut CompilerContext, call_expr: &ast::CallExpr) -> Result<Option<ast::Type>> {
    let mut arg_types = Vec::new();
    for argument in call_expr.arguments.iter() {
        arg_types.push(compile_expr(ctx, argument)?);
    }

    let callee_name = call_expr.callee.source();

    let mut matched_index = None;
    let mut matched_return = None;

    if let Some(signatures) = ctx.registry.functions.get(callee_name) {
        for sig in signatures {
            if sig.param_types == arg_types {
                matched_index = Some(sig.wasm_function_index);
                matched_return = Some(sig.return_type.clone());
                break;
            }
        }
    }

    if let Some(idx) = matched_index {
        ctx.emit(Instruction::Call(idx));
        let ret = matched_return.unwrap();
        if ret == ast::Type::Void {
            return Ok(None);
        } else {
            return Ok(Some(ret));
        }
    }

    if ctx.registry.functions.contains_key(callee_name) {
        return Err(anyhow!(
            "Function '{}' does not support arguments of type {:?}",
            callee_name,
            arg_types
        ));
    }

    Err(anyhow!("Unknown function '{}'", callee_name))
}
