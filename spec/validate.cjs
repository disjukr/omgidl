// Generated from main.tsp by build.mjs.
"use strict";
module.exports = validate20;
module.exports.default = validate20;
const schema31 = {"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"urn:omgidl:config:v1","type":"object","properties":{"version":{"type":"string","const":"v1","description":"Selects the configuration format."},"modules":{"type":"array","items":{"$ref":"#/$defs/Module"},"minItems":1,"uniqueItems":true,"description":"Module directories in include search order."}},"required":["version","modules"],"unevaluatedProperties":{"not":{}},"description":"Configuration for one OMG IDL workspace folder.","$defs":{"Module":{"type":"object","properties":{"path":{"$ref":"#/$defs/ModulePath"}},"required":["path"],"unevaluatedProperties":{"not":{}},"description":"An include search root relative to the workspace folder."},"ModulePath":{"type":"string","pattern":"^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$","description":"A literal directory path. Use \".\" for the workspace directory itself.","not":{"pattern":"(^|/)\\.\\.(/|$)|(^|/)\\./|/\\.$"}}}};
const schema32 = {"type":"object","properties":{"path":{"$ref":"#/$defs/ModulePath"}},"required":["path"],"unevaluatedProperties":{"not":{}},"description":"An include search root relative to the workspace folder."};
const schema33 = {"type":"string","pattern":"^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$","description":"A literal directory path. Use \".\" for the workspace directory itself.","not":{"pattern":"(^|/)\\.\\.(/|$)|(^|/)\\./|/\\.$"}};
const pattern4 = new RegExp("(^|/)\\.\\.(/|$)|(^|/)\\./|/\\.$", "u");
const pattern5 = new RegExp("^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$", "u");

function validate21(data, {instancePath="", parentData, parentDataProperty, rootData=data, dynamicAnchors={}}={}){
let vErrors = null;
let errors = 0;
const evaluated0 = validate21.evaluated;
if(evaluated0.dynamicProps){
evaluated0.props = undefined;
}
if(evaluated0.dynamicItems){
evaluated0.items = undefined;
}
if(errors === 0){
if(data && typeof data == "object" && !Array.isArray(data)){
let missing0;
if((data.path === undefined) && (missing0 = "path")){
validate21.errors = [{instancePath,schemaPath:"#/required",keyword:"required",params:{missingProperty: missing0},message:"must have required property '"+missing0+"'"}];
return false;
}
else {
if(data.path !== undefined){
let data0 = data.path;
const _errs1 = errors;
const _errs2 = errors;
const _errs4 = errors;
const _errs5 = errors;
if(typeof data0 === "string"){
if(!pattern4.test(data0)){
const err0 = {};
if(vErrors === null){
vErrors = [err0];
}
else {
vErrors.push(err0);
}
errors++;
}
}
var valid2 = _errs5 === errors;
if(valid2){
validate21.errors = [{instancePath:instancePath+"/path",schemaPath:"#/$defs/ModulePath/not",keyword:"not",params:{},message:"must NOT be valid"}];
return false;
}
else {
errors = _errs4;
if(vErrors !== null){
if(_errs4){
vErrors.length = _errs4;
}
else {
vErrors = null;
}
}
}
if(errors === _errs2){
if(typeof data0 === "string"){
if(!pattern5.test(data0)){
validate21.errors = [{instancePath:instancePath+"/path",schemaPath:"#/$defs/ModulePath/pattern",keyword:"pattern",params:{pattern: "^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$"},message:"must match pattern \""+"^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$"+"\""}];
return false;
}
}
else {
validate21.errors = [{instancePath:instancePath+"/path",schemaPath:"#/$defs/ModulePath/type",keyword:"type",params:{type: "string"},message:"must be string"}];
return false;
}
}
var valid0 = _errs1 === errors;
}
else {
var valid0 = true;
}
if(valid0){
for(const key0 in data){
if(key0 !== "path"){
const _errs7 = errors;
validate21.errors = [{instancePath:instancePath+"/" + key0.replace(/~/g, "~0").replace(/\//g, "~1"),schemaPath:"#/unevaluatedProperties/not",keyword:"not",params:{},message:"must NOT be valid"}];
return false;
var valid3 = _errs7 === errors;
if(!valid3){
break;
}
}
}
}
}
}
else {
validate21.errors = [{instancePath,schemaPath:"#/type",keyword:"type",params:{type: "object"},message:"must be object"}];
return false;
}
}
validate21.errors = vErrors;
return errors === 0;
}
validate21.evaluated = {"props":true,"dynamicProps":false,"dynamicItems":false};

const func0 = require("ajv/dist/runtime/equal").default;

function validate20(data, {instancePath="", parentData, parentDataProperty, rootData=data, dynamicAnchors={}}={}){
/*# sourceURL="urn:omgidl:config:v1" */;
let vErrors = null;
let errors = 0;
const evaluated0 = validate20.evaluated;
if(evaluated0.dynamicProps){
evaluated0.props = undefined;
}
if(evaluated0.dynamicItems){
evaluated0.items = undefined;
}
if(errors === 0){
if(data && typeof data == "object" && !Array.isArray(data)){
let missing0;
if(((data.version === undefined) && (missing0 = "version")) || ((data.modules === undefined) && (missing0 = "modules"))){
validate20.errors = [{instancePath,schemaPath:"#/required",keyword:"required",params:{missingProperty: missing0},message:"must have required property '"+missing0+"'"}];
return false;
}
else {
if(data.version !== undefined){
let data0 = data.version;
const _errs1 = errors;
if(typeof data0 !== "string"){
validate20.errors = [{instancePath:instancePath+"/version",schemaPath:"#/properties/version/type",keyword:"type",params:{type: "string"},message:"must be string"}];
return false;
}
if("v1" !== data0){
validate20.errors = [{instancePath:instancePath+"/version",schemaPath:"#/properties/version/const",keyword:"const",params:{allowedValue: "v1"},message:"must be equal to constant"}];
return false;
}
var valid0 = _errs1 === errors;
}
else {
var valid0 = true;
}
if(valid0){
if(data.modules !== undefined){
let data1 = data.modules;
const _errs3 = errors;
if(errors === _errs3){
if(Array.isArray(data1)){
if(data1.length < 1){
validate20.errors = [{instancePath:instancePath+"/modules",schemaPath:"#/properties/modules/minItems",keyword:"minItems",params:{limit: 1},message:"must NOT have fewer than 1 items"}];
return false;
}
else {
var valid1 = true;
const len0 = data1.length;
for(let i0=0; i0<len0; i0++){
const _errs5 = errors;
if(!(validate21(data1[i0], {instancePath:instancePath+"/modules/" + i0,parentData:data1,parentDataProperty:i0,rootData,dynamicAnchors}))){
vErrors = vErrors === null ? validate21.errors : vErrors.concat(validate21.errors);
errors = vErrors.length;
}
var valid1 = _errs5 === errors;
if(!valid1){
break;
}
}
if(valid1){
let i1 = data1.length;
let j0;
if(i1 > 1){
outer0:
for(;i1--;){
for(j0 = i1; j0--;){
if(func0(data1[i1], data1[j0])){
validate20.errors = [{instancePath:instancePath+"/modules",schemaPath:"#/properties/modules/uniqueItems",keyword:"uniqueItems",params:{i: i1, j: j0},message:"must NOT have duplicate items (items ## "+j0+" and "+i1+" are identical)"}];
return false;
break outer0;
}
}
}
}
}
}
}
else {
validate20.errors = [{instancePath:instancePath+"/modules",schemaPath:"#/properties/modules/type",keyword:"type",params:{type: "array"},message:"must be array"}];
return false;
}
}
var valid0 = _errs3 === errors;
}
else {
var valid0 = true;
}
if(valid0){
for(const key0 in data){
if((key0 !== "version") && (key0 !== "modules")){
const _errs7 = errors;
validate20.errors = [{instancePath:instancePath+"/" + key0.replace(/~/g, "~0").replace(/\//g, "~1"),schemaPath:"#/unevaluatedProperties/not",keyword:"not",params:{},message:"must NOT be valid"}];
return false;
var valid3 = _errs7 === errors;
if(!valid3){
break;
}
}
}
}
}
}
}
else {
validate20.errors = [{instancePath,schemaPath:"#/type",keyword:"type",params:{type: "object"},message:"must be object"}];
return false;
}
}
validate20.errors = vErrors;
return errors === 0;
}
validate20.evaluated = {"props":true,"dynamicProps":false,"dynamicItems":false};
