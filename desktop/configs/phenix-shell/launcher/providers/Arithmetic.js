// Pure arithmetic parser and bottom-up reducer, shared by launcher entry points.
function looksLikeMath(expression) {
    const text = normalizeExpression(expression);
    if (!text)
        return false;

    if (/^\(+\s*$/.test(text))
        return true;

    if (/(?:^|[+\-*/%^()])\s*(sqrt|sin|cos|tan|abs|floor|ceil|round)\s*\(/.test(text))
        return true;

    return /\d/.test(text) && /[+\-*/%^()]/.test(text) && /^[0-9+\-*/%^().,\s]+$/.test(text);
}

function normalizeExpression(expression) {
    return expression.replace(/,/g, ".").replace(/×/g, "*").replace(/÷/g, "/")
        .replace(/−/g, "-").trim().toLowerCase();
}

function tokenize(expression) {
    const tokens = [];
    const text = normalizeExpression(expression);
    let index = 0;

    while (index < text.length) {
        const current = text[index];
        if (/\s/.test(current)) {
            index += 1;
            continue;
        }

        if (/[0-9.]/.test(current)) {
            let end = index + 1;
            while (end < text.length && /[0-9.]/.test(text[end]))
                end += 1;
            const numberText = text.slice(index, end);
            const value = Number(numberText);
            if (!isFinite(value))
                throw new Error("Invalid number");
            tokens.push({ type: "number", value: value });
            index = end;
            continue;
        }

        if (/[a-z]/.test(current)) {
            let end = index + 1;
            while (end < text.length && /[a-z]/.test(text[end]))
                end += 1;
            tokens.push({ type: "name", value: text.slice(index, end) });
            index = end;
            continue;
        }

        if ("+-*/%^()".indexOf(current) >= 0) {
            tokens.push({ type: current, value: current });
            index += 1;
            continue;
        }

        throw new Error("Invalid character");
    }

    return tokens;
}

function parseExpression(tokens, allowIncomplete) {
    let index = 0;
    function take(type) {
        if (tokens[index]?.type !== type)
            return false;
        index++;
        return true;
    }

    function group(name) {
        const child = additive();
        const closed = take(")");
        if (!closed && (!allowIncomplete || index < tokens.length))
            throw new Error("Expected closing parenthesis");
        return { kind: "group", name: name, child: child, closed: closed };
    }

    function primary() {
        const token = tokens[index];
        if (allowIncomplete && (!token || token.type === ")"))
            return { kind: "hole" };
        if (!token)
            throw new Error("Unexpected end");
        if (take("number"))
            return { kind: "number", value: token.value };
        if (take("name")) {
            if (!/^(sqrt|sin|cos|tan|abs|floor|ceil|round)$/.test(token.value) || !take("("))
                throw new Error("Expected supported function call");
            return group(token.value);
        }
        if (take("("))
            return group("");
        throw new Error("Unexpected token");
    }

    function chain(parseOperand, operators) {
        let left = parseOperand();
        while (tokens[index] && operators.includes(tokens[index].type)) {
            const op = tokens[index++].type;
            left = { kind: "binary", op: op, left: left, right: parseOperand() };
        }
        return left;
    }

    function power() {
        const left = primary();
        return take("^") ? { kind: "binary", op: "^", left: left, right: unary() } : left;
    }

    function unary() {
        const token = tokens[index];
        if (take("+") || take("-"))
            return { kind: "unary", op: token.type, child: unary() };
        return power();
    }

    function multiplicative() { return chain(unary, ["*", "/", "%"]); }
    function additive() { return chain(multiplicative, ["+", "-"]); }

    const ast = additive();
    if (index !== tokens.length)
        throw new Error("Unexpected trailing token");
    return ast;
}

// Fold children before the parent. Open groups and missing operands stay
// incomplete even when a sibling or their contents can be calculated.
function reduce(ast) {
    function folded(value) {
        if (!isFinite(value))
            throw new Error("Invalid result");
        return { kind: "number", value: value };
    }
    switch (ast.kind) {
    case "hole":
    case "number":
        return ast;
    case "group": {
        const child = reduce(ast.child);
        if (ast.closed && child.kind === "number")
            return ast.name ? folded(applyFunction(ast.name, child.value)) : child;
        return Object.assign({}, ast, { child: child });
    }
    case "unary": {
        const child = reduce(ast.child);
        return child.kind === "number"
            ? folded(ast.op === "-" ? -child.value : child.value)
            : Object.assign({}, ast, { child: child });
    }
    case "binary": {
        const left = reduce(ast.left);
        const right = reduce(ast.right);
        return left.kind === "number" && right.kind === "number"
            ? folded(binaryValue(ast.op, left.value, right.value))
            : Object.assign({}, ast, { left: left, right: right });
    }
    }
    throw new Error("Unknown expression node");
}

function binaryValue(op, left, right) {
    switch (op) {
    case "+": return left + right;
    case "-": return left - right;
    case "*": return left * right;
    case "/": return left / right;
    case "%": return left % right;
    case "^": return Math.pow(left, right);
    }
    throw new Error("Unknown operator");
}

function display(ast) {
    switch (ast.kind) {
    case "hole": return "…";
    case "number": return formatResult(ast.value);
    case "group":
        return ast.name + "(" + display(ast.child) + ")";
    case "unary": return (ast.op === "-" ? "−" : ast.op) + display(ast.child);
    case "binary": {
        const symbols = { "*": "×", "/": "÷", "-": "−" };
        const left = display(ast.left);
        const wrapNegative = ["^", "*", "/"].includes(ast.op)
            && ast.left.kind === "number" && ast.left.value < 0;
        return (wrapNegative ? "(" + left + ")" : left)
            + " " + (symbols[ast.op] || ast.op) + " " + display(ast.right);
    }
    }
    return "";
}

function applyFunction(name, argument) {
    switch (name) {
    case "sqrt": return Math.sqrt(argument);
    case "sin": return Math.sin(argument);
    case "cos": return Math.cos(argument);
    case "tan": return Math.tan(argument);
    case "abs": return Math.abs(argument);
    case "floor": return Math.floor(argument);
    case "ceil": return Math.ceil(argument);
    case "round": return Math.round(argument);
    default: throw new Error("Unsupported function");
    }
}

function evaluate(expression, allowIncomplete) {
    const value = reduce(parseExpression(tokenize(expression), allowIncomplete));
    if (value.kind === "number")
        return value.value;
    const text = display(value);
    return { text: text, closingCount: missingClosers(value), hasHole: text.includes("…") };
}

function missingClosers(ast) {
    switch (ast.kind) {
    case "group": return Number(!ast.closed) + missingClosers(ast.child);
    case "unary": return missingClosers(ast.child);
    case "binary": return missingClosers(ast.left) + missingClosers(ast.right);
    default: return 0;
    }
}

function formatResult(value) {
    return Number(value.toPrecision(14)).toString();
}
