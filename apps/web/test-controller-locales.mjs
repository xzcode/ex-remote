import assert from "node:assert/strict";
import {LANGUAGES,localeCoverage,localeText,resolveLanguage} from "./controller-ui.js";
const languages=["en","zh","de","fr","es","pt","ja","ko"];
assert.deepEqual(LANGUAGES,["system",...languages]);
const menu=["Connect","Devices","History","Settings"],seen=new Set();
for(const language of languages){
    const coverage=localeCoverage(language);
    assert.equal(coverage.total,217);assert.equal(coverage.translated,coverage.total);
    const text=menu.map(k=>localeText(language,k)).join("|");assert(!seen.has(text));seen.add(text);
    const key="I verified the identities and request one {scope} session (up to {duration}). Separate host approval is required.";
    const consent=localeText(language,key,{scope:"SCOPE-TEST",duration:"DURATION-TEST"});
    assert(consent.includes("SCOPE-TEST")&&consent.includes("DURATION-TEST")&&!consent.includes("{"));
    const screens=localeText(language,"Display {index} of {count}",{index:2,count:4});assert(screens.includes("2")&&screens.includes("4"));
    assert.equal(localeText(language,"unknown diagnostic"),"unknown diagnostic");
    assert.equal(resolveLanguage("system",[language+"-XX"]),language);
    assert.equal(resolveLanguage(language,["en-US"]),language);
}
assert.equal(resolveLanguage("invalid",["xx","pt-BR"]),"pt");
assert.equal(resolveLanguage("system",["xx"]),"en");
assert.equal(resolveLanguage("system",["constructor"]),"en");
console.log("PASS eight controller languages, complete fixed-key coverage, locale fallback and consent placeholders");
