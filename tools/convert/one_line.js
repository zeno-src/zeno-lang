// kept: 2
// Two kept statements on one line each have a name of their own.
let n = 0; const id = setInterval(() => { n += 1; if (n === 3) { clearInterval(id); console.log("done", n); } }, 1);
