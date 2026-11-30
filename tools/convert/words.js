#!/usr/bin/env node
// kept: all
// A program that reads the words it is given: the converter gives them
// to it, and `process.argv[1]` is the name of the file.
const path = require("path")
const given = process.argv.slice(2)
console.log(`${path.basename(process.argv[1])} was given ${given.length} words`)
