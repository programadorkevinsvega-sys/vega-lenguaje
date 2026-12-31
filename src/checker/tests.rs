use crate::ast::Expr;
use crate::checker::{
    check_program_with, Access, Checker, Env, Loan, LoanKind, PlacePath, Projection,
};
use crate::contracts::ContractRegistry;
use crate::lexer::Lexer;
use crate::parser::Parser;
use std::collections::{HashMap, HashSet};

#[path = "tests_support.rs"]
mod support;

#[path = "tests_cases_calls_views.rs"]
mod cases_calls_views;
#[path = "tests_cases_flow.rs"]
mod cases_flow;
#[path = "tests_cases_partial_moves.rs"]
mod cases_partial_moves;
#[path = "tests_cases_paths.rs"]
mod cases_paths;
