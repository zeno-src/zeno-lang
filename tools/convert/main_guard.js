// kept: 2
// require.main === module is true in the program run (decisions 156.22; audit convert-js-java-6).
function main() { console.log("run"); }
if (require.main === module) {
    main();
}
