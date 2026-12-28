def patch(path, pairs):
    s = open(path, encoding='utf-8').read()
    for old, new in pairs:
        if old not in s:
            raise SystemExit('missing pattern in %s: %r' % (path, old[:60]))
        s = s.replace(old, new)
    open(path, 'w', encoding='utf-8').write(s)

codegen_pairs = [
    ('fn __qjson_eq<T: QToJson>(j: &QJson, v: &T) -> bool { j == &v.qtojson() }',
     'fn __qjson_eq<T: QToJson>(j: &QJson, v: &T) -> bool { j == &v.qtojson() }\nfn __qjson_py(v: &QJson) -> String { v.__py() }'),
]

parser_pairs = [
    ('''    fn is_aug_assign(t: &Token) -> Option<BinOp> {
        match t {
            Token::PlusAssign => Some(BinOp::Add),
            Token::MinusAssign => Some(BinOp::Sub),
            Token::StarAssign => Some(BinOp::Mul),
            Token::SlashAssign => Some(BinOp::Div),
            Token::FloorDivAssign => Some(BinOp::FloorDiv),
            Token::PowAssign => Some(BinOp::Pow),
            _ => None,
        }
    }
''',
     '''    fn is_aug_assign(t: &Token) -> Option<BinOp> {
        match t {
            Token::PlusAssign => Some(BinOp::Add),
            Token::MinusAssign => Some(BinOp::Sub),
            Token::StarAssign => Some(BinOp::Mul),
            Token::SlashAssign => Some(BinOp::Div),
            Token::FloorDivAssign => Some(BinOp::FloorDiv),
            Token::PowAssign => Some(BinOp::Pow),
            _ => None,
        }
    }

    fn parse_assign_rhs(&mut self) -> Result<Expr, String> {
        let first = self.parse_expr()?;
        if self.at(&Token::Comma) {
            let mut items = vec![first];
            while self.at(&Token::Comma) {
                self.next();
                if self.at(&Token::Newline) {
                    break;
                }
                items.push(self.parse_expr()?);
            }
            Ok(Expr::Tuple(items))
        } else {
            Ok(first)
        }
    }
'''),
    ('''                    self.expect(&Token::Assign)?;
                    let value = self.parse_expr()?;
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::TupleAssign { targets, value });''',
     '''                    self.expect(&Token::Assign)?;
                    let value = self.parse_assign_rhs()?;
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::TupleAssign { targets, value });'''),
    ('''                if is_assign {
                    let name = self.expect_name()?;
                    let op = self.next();
                    let value = self.parse_expr()?;
                    self.expect(&Token::Newline)?;
                    match op {
                        Token::Assign => Ok(Stmt::Assign { name, value }),''',
     '''                if is_assign {
                    let name = self.expect_name()?;
                    let op = self.next();
                    let value = if op == Token::Assign {
                        self.parse_assign_rhs()?
                    } else {
                        self.parse_expr()?
                    };
                    self.expect(&Token::Newline)?;
                    match op {
                        Token::Assign => Ok(Stmt::Assign { name, value }),'''),
    ('''                    if self.at(&Token::Assign) {
                        self.next();
                        let value = self.parse_expr()?;
                        self.expect(&Token::Newline)?;
                        match e {
                            Expr::Index { obj, idx } => Ok(Stmt::IndexAssign {''',
     '''                    if self.at(&Token::Assign) {
                        self.next();
                        let value = self.parse_assign_rhs()?;
                        self.expect(&Token::Newline)?;
                        match e {
                            Expr::Index { obj, idx } => Ok(Stmt::IndexAssign {'''),
]

patch('src/codegen.rs', codegen_pairs)
patch('src/parser.rs', parser_pairs)
print('patched')
