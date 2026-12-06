// Licensed to Julian Hyde under one or more contributor license
// agreements.  See the NOTICE file distributed with this work
// for additional information regarding copyright ownership.
// Julian Hyde licenses this file to you under the Apache
// License, Version 2.0 (the "License"); you may not use this
// file except in compliance with the License.  You may obtain a
// copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing,
// software distributed under the License is distributed on an
// "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND,
// either express or implied.  See the License for the specific
// language governing permissions and limitations under the
// License.

//! The `foodmart` data set, as morel-java's script tests bind it, built
//! from the `foodmart-data` crate.

use foodmart_data::{TABLES, Table};
use morel::compile::types::{Label, PrimitiveType, Type};
use morel::eval::decimal;
use morel::eval::val::Val;
use morel::shell::Kernel;
use morel::shell::kernel::DataSetTable;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Whether morel-java's harness binds its data sets, `foodmart` and
/// `scott`, for a script (see the `loadDictionary` condition in
/// morel-java's `Script.java`). morel-rust binds `scott` for every
/// script, and `foodmart` for these only, so that the environment that
/// other scripts list does not have it.
pub fn binds_data_sets(file_name: &str) -> bool {
    const SCRIPTS: [&str; 18] = [
        "blog",
        "dual",
        "dummy",
        "dummy2",
        "foreign",
        "hybrid",
        "logic",
        "pretty",
        "spark",
        "spark-disabled",
        "spark-divergence",
        "spark-error",
        "spark-exec",
        "spark-live",
        "spark-plan",
        "spark-plan-generated",
        "such-that",
        "triple",
    ];
    let base = file_name.rsplit('/').next().unwrap_or(file_name);
    let stem = base
        .strip_suffix(".smli")
        .or_else(|| base.strip_suffix(".sml"))
        .unwrap_or(base);
    SCRIPTS.contains(&stem)
}

/// The columns, `table.column`, whose type is an option. A copy of the
/// list in morel-java's `BuiltInDataSet.FOODMART`. Other columns are not
/// options, even where the database declares them nullable; none of them
/// has an empty value.
const NULLABLE: [&str; 41] = [
    "account.account_parent",
    "account.Custom_Members",
    "category.category_parent",
    "category.category_rollup",
    "customer.mi",
    "customer.address2",
    "customer.address3",
    "customer.address4",
    "employee.end_date",
    "promotion.start_date",
    "promotion.end_date",
    "reserve_employee.position_id",
    "reserve_employee.position_title",
    "reserve_employee.hire_date",
    "reserve_employee.end_date",
    "store.store_manager",
    "store.store_phone",
    "store.store_fax",
    "store.first_opened_date",
    "store.last_remodel_date",
    "store.store_sqft",
    "store.grocery_sqft",
    "store.frozen_sqft",
    "store.meat_sqft",
    "store_ragged.store_city",
    "store_ragged.store_manager",
    "store_ragged.store_phone",
    "store_ragged.store_fax",
    "store_ragged.first_opened_date",
    "store_ragged.last_remodel_date",
    "store_ragged.store_sqft",
    "store_ragged.grocery_sqft",
    "store_ragged.frozen_sqft",
    "store_ragged.meat_sqft",
    "time_by_day.fiscal_period",
    "warehouse.wa_address2",
    "warehouse.wa_address3",
    "warehouse.wa_address4",
    "warehouse.warehouse_owner_name",
    "warehouse.warehouse_phone",
    "warehouse.warehouse_fax",
];

/// The Morel type of a column's values, as morel-java's JDBC adapter
/// maps its SQL type.
#[derive(Copy, Clone, PartialEq)]
enum Kind {
    Bool,
    Decimal,
    Int,
    Real,
    String,
    Timestamp,
}

/// A column of a foodmart table as Morel sees it.
#[derive(Clone)]
struct Column {
    /// The name, lower-cased.
    name: String,
    /// The position of the column in the CSV file.
    index: usize,
    kind: Kind,
    nullable: bool,
}

/// Returns a table's columns in the order of their fields in a row,
/// which is label order.
fn columns(table: &Table) -> Vec<Column> {
    let mut columns: Vec<Column> = table
        .columns
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let base = c.sql_type.split('(').next().unwrap_or("");
            let kind = match base {
                "BIGINT" | "INTEGER" | "SMALLINT" => Kind::Int,
                "BOOLEAN" => Kind::Bool,
                "DECIMAL" => Kind::Decimal,
                "DOUBLE" => Kind::Real,
                "TIMESTAMP" => Kind::Timestamp,
                // VARCHAR and DATE.
                _ => Kind::String,
            };
            let qualified = format!("{}.{}", table.name, c.name);
            Column {
                name: c.name.to_lowercase(),
                index,
                kind,
                nullable: NULLABLE.contains(&qualified.as_str()),
            }
        })
        .collect();
    columns.sort_by(|a, b| a.name.cmp(&b.name));
    columns
}

/// Returns the type of a table's rows, such as `{day:int,
/// week_day:string}`.
fn row_type(columns: &[Column]) -> Type {
    let fields: BTreeMap<Label, Rc<Type>> = columns
        .iter()
        .map(|c| {
            let t = match c.kind {
                Kind::Bool => Type::Primitive(PrimitiveType::Bool),
                Kind::Decimal => Type::Data("decimal".to_string(), vec![]),
                Kind::Int => Type::Primitive(PrimitiveType::Int),
                Kind::Real => Type::Primitive(PrimitiveType::Real),
                Kind::String | Kind::Timestamp => {
                    Type::Primitive(PrimitiveType::String)
                }
            };
            let t = if c.nullable {
                Type::Named(vec![Rc::new(t)], "option".to_string())
            } else {
                t
            };
            (Label::String(c.name.clone()), Rc::new(t))
        })
        .collect();
    Type::Record(false, fields)
}

/// Reads a table's rows. The data is embedded and tested, so a value
/// that does not parse is a programming error, and panics.
fn rows(table: &Table, columns: &[Column]) -> Vec<Val> {
    table
        .rows()
        .enumerate()
        .map(|(i, record)| {
            let row = columns
                .iter()
                .map(|c| {
                    value(c, &record[c.index]).unwrap_or_else(|e| {
                        panic!("{} row {}: {e}", table.name, i + 1)
                    })
                })
                .collect();
            Val::List(Rc::new(row))
        })
        .collect()
}

/// Converts a CSV field to a value of a column's type, as morel-java's
/// converters do (see its `Converters.java`). An empty field is `NONE` if
/// the column is nullable. A date is its text, `1997-01-01`; a timestamp
/// is its text to the second, `1998-01-07 00:00:00`, where the CSV file
/// has `1998-01-07 00:00:00.0`. An int wider than 32 bits keeps its low 32
/// bits, as Java's `intValue()` does; `customer.account_num` has such
/// values. A double is narrowed, as Java's `floatValue()` narrows it.
fn value(c: &Column, s: &str) -> Result<Val, String> {
    if c.nullable {
        if s.is_empty() {
            return Ok(Val::Unit);
        }
        let column = Column {
            nullable: false,
            ..c.clone()
        };
        return Ok(Val::Some(Box::new(value(&column, s)?)));
    }
    if s.is_empty() {
        return Err(format!(
            "{}: empty value in a column that is not an option",
            c.name
        ));
    }
    match c.kind {
        Kind::Bool => s
            .parse::<bool>()
            .map(Val::Bool)
            .map_err(|e| format!("{}: {e}", c.name)),
        Kind::Decimal => decimal::parse_exact(s)
            .map(Val::Decimal)
            .ok_or_else(|| format!("{}: bad decimal {s:?}", c.name)),
        #[allow(clippy::cast_possible_truncation)]
        Kind::Int => s
            .parse::<i64>()
            .map(|i| Val::Int(i as i32))
            .map_err(|e| format!("{}: {e}", c.name)),
        #[allow(clippy::cast_possible_truncation)]
        Kind::Real => s
            .parse::<f64>()
            .map(|f| Val::Real(f as f32))
            .map_err(|e| format!("{}: {e}", c.name)),
        Kind::String => Ok(Val::String(s.into())),
        Kind::Timestamp => {
            Ok(Val::String(s.split('.').next().unwrap_or(s).into()))
        }
    }
}

/// Binds `foodmart` in a kernel: a record with a field for each table of
/// the `foodmart-data` crate, whose rows are read when first needed.
pub fn bind(kernel: &mut Kernel) {
    let tables = TABLES
        .iter()
        .map(|table| {
            let columns = columns(table);
            DataSetTable {
                name: table.name.to_lowercase(),
                row_type: row_type(&columns),
                rows: Box::new(move || rows(table, &columns)),
            }
        })
        .collect();
    kernel.bind_data_set("foodmart", tables);
}

/// Checks that every value in every foodmart table converts to its
/// column's type, and that the columns that are not options have no
/// empty values.
#[test]
fn foodmart_values() {
    for table in &TABLES {
        let columns = columns(table);
        assert!(!rows(table, &columns).is_empty(), "{}: no rows", table.name);
    }
}
