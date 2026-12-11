#!/usr/bin/env node
// Réglage des paramètres de la recherche par SPSA (« simultaneous
// perturbation stochastic approximation »), avec fastchess pour arbitre.
//
// À chaque itération, tous les paramètres sont décalés en même temps, chacun
// d'un pas dans un sens tiré au hasard : un moteur joue avec les valeurs
// décalées dans un sens, l'autre avec les valeurs décalées dans l'autre. Les
// deux moteurs jouent quelques paires de parties (chaque ouverture deux fois,
// couleurs inversées) ; chaque paramètre bouge alors vers le côté qui a gagné
// le plus de parties. Le bruit de chaque mini-match est énorme, mais il se
// moyenne sur des milliers d'itérations, et le coût d'une itération ne dépend
// pas du nombre de paramètres.
//
// Les paramètres et leurs réglages suivent le format d'OpenBench, une ligne
// par paramètre :
//
//     nom, int, valeur, min, max, c_end, r_end
//
// `c_end` est le décalage à la fin du réglage (de l'ordre de 1/20 de
// l'intervalle), `r_end` le taux d'apprentissage à la fin (0,002 d'habitude).
// Le moteur doit offrir chaque paramètre comme option UCI de ce nom : c'est le
// cas de Prime compilé avec `--features tune`, dont `prime spsa` écrit ces
// lignes.
//
// L'état est enregistré après chaque itération : relancer la même commande
// reprend le réglage là où il s'était arrêté.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));

const usage = `Usage: node tournament/spsa.mjs --engine FILE --params FILE [options]

Tune search parameters by SPSA: each iteration plays a few game pairs between
two copies of the engine, with all parameters shifted in opposite random
directions, and moves each parameter towards the winning side.

  --engine FILE        engine offering each parameter as a UCI option
                       (Prime built with --features tune)
  --params FILE        parameters, one per line: name, int, value, min, max,
                       c_end, r_end (OpenBench format; \`prime spsa\` writes them)
  --state FILE         tuning state, to resume (default:
                       tournament/results/spsa-<params name>.json)
  --iterations N       total number of iterations (default 2000)
  --pairs N            game pairs per iteration (default: the concurrency)
  --tc TC              time control (default 5+0.05)
  --concurrency N      games played at the same time (default: processors - 1)
  --openings FILE      EPD opening book (default tournament/openings.epd)
  --hash MB            hash table size of each engine (default 16)

Environment:
  FASTCHESS            fastchess executable (default: fastchess from the PATH)`;

function die(message) {
    console.error(`spsa: ${message}`);
    process.exit(1);
}

// --- Options ------------------------------------------------------------------

const settings = {
    engine: null,
    params: null,
    state: null,
    iterations: 2000,
    pairs: null,
    tc: '5+0.05',
    concurrency: Math.max(1, os.cpus().length - 1),
    openings: path.join(scriptDir, 'openings.epd'),
    hash: 16,
};
const args = process.argv.slice(2);
for (let i = 0; i < args.length; i++) {
    const option = args[i];
    if (option === '-h' || option === '--help') {
        console.log(usage);
        process.exit(0);
    }
    const value = args[++i];
    if (value === undefined) die(`${option}: missing value`);
    switch (option) {
        case '--engine': settings.engine = value; break;
        case '--params': settings.params = value; break;
        case '--state': settings.state = value; break;
        case '--iterations': settings.iterations = positive(option, value); break;
        case '--pairs': settings.pairs = positive(option, value); break;
        case '--tc': settings.tc = value; break;
        case '--concurrency': settings.concurrency = positive(option, value); break;
        case '--openings': settings.openings = value; break;
        case '--hash': settings.hash = positive(option, value); break;
        default: die(`unknown option ${option} (see --help)`);
    }
}
function positive(option, value) {
    const number = Number(value);
    if (!Number.isInteger(number) || number < 1) die(`${option}: expected a positive number`);
    return number;
}
if (!settings.engine || !settings.params) die('--engine and --params are required (see --help)');
if (!fs.existsSync(settings.engine)) die(`engine not found: ${settings.engine}`);
if (!fs.existsSync(settings.openings)) die(`opening book not found: ${settings.openings}`);
settings.pairs ??= settings.concurrency;
settings.state ??= path.join(
    scriptDir,
    'results',
    `spsa-${path.basename(settings.params).replace(/\.[^.]*$/, '')}.json`,
);
const fastchess = process.env.FASTCHESS || 'fastchess';

// --- Paramètres -----------------------------------------------------------------

// Une ligne : nom, int, valeur, min, max, c_end, r_end.
function readParams(file) {
    const params = [];
    for (const [number, raw] of fs.readFileSync(file, 'utf8').split(/\r?\n/).entries()) {
        const line = raw.replace(/#.*/, '').trim();
        if (!line) continue;
        const fields = line.split(',').map((field) => field.trim());
        if (fields.length !== 7 || fields[1] !== 'int') {
            die(`${file}:${number + 1}: expected "name, int, value, min, max, c_end, r_end"`);
        }
        const [name, , value, min, max, cEnd, rEnd] = fields;
        const numbers = [value, min, max, cEnd, rEnd].map(Number);
        if (numbers.some((x) => !Number.isFinite(x)) || numbers[1] > numbers[2] || numbers[3] <= 0) {
            die(`${file}:${number + 1}: invalid numbers`);
        }
        params.push({ name, value: numbers[0], min: numbers[1], max: numbers[2], cEnd: numbers[3], rEnd: numbers[4] });
    }
    if (params.length === 0) die(`${file}: no parameter`);
    return params;
}

// Constantes de SPSA, comme OpenBench : le décalage c et le pas a décroissent
// au fil des itérations, jusqu'à c_end et a_end = r_end × c_end² à la fin.
const ALPHA = 0.602;
const GAMMA = 0.101;

const params = readParams(settings.params);
const total = settings.iterations;
const A = 0.1 * total;
for (const param of params) {
    param.c = param.cEnd * total ** GAMMA;
    param.a = param.rEnd * param.cEnd ** 2 * (A + total) ** ALPHA;
}

// État : itérations faites et valeurs courantes (flottantes : les petits pas
// s'accumulent même si le moteur reçoit des valeurs arrondies).
let state = { iteration: 0, values: {}, wins: 0, losses: 0, draws: 0 };
if (fs.existsSync(settings.state)) {
    state = JSON.parse(fs.readFileSync(settings.state, 'utf8'));
    console.log(`Resuming from ${settings.state}: iteration ${state.iteration}/${total}`);
}
for (const param of params) {
    if (!(param.name in state.values)) state.values[param.name] = param.value;
}
fs.mkdirSync(path.dirname(settings.state), { recursive: true });
const logFile = settings.state.replace(/\.json$/, '') + '.csv';
if (!fs.existsSync(logFile)) {
    fs.writeFileSync(logFile, ['iteration', 'wins', 'losses', 'draws', ...params.map((p) => p.name)].join(',') + '\n');
}

function saveState() {
    const temporary = settings.state + '.tmp';
    fs.writeFileSync(temporary, JSON.stringify(state, null, 2) + '\n');
    fs.renameSync(temporary, settings.state);
}

const clamp = (x, min, max) => Math.min(max, Math.max(min, x));

// --- Une itération ------------------------------------------------------------

// Joue `pairs` paires de parties entre le moteur aux valeurs `plus` et celui
// aux valeurs `minus` ; renvoie les victoires, défaites et nulles du premier.
function play(plus, minus) {
    const engine = (name, values) => [
        '-engine', `cmd=${settings.engine}`, `name=${name}`,
        ...Object.entries(values).map(([option, value]) => `option.${option}=${value}`),
    ];
    const outname = settings.state.replace(/\.json$/, '') + '-fastchess.json';
    const fastchessArgs = [
        ...engine('plus', plus),
        ...engine('minus', minus),
        '-each', 'proto=uci', `tc=${settings.tc}`, `option.Hash=${settings.hash}`,
        '-openings', `file=${settings.openings}`, 'format=epd', 'order=random',
        '-srand', String(Math.floor(Math.random() * 2 ** 31)),
        '-repeat', '-games', '2', '-rounds', String(settings.pairs),
        '-concurrency', String(settings.concurrency),
        '-draw', 'movenumber=40', 'movecount=8', 'score=10',
        '-resign', 'movecount=3', 'score=600', 'twosided=true',
        '-recover',
        '-output', 'format=cutechess',
        '-config', `outname=${outname}`,
    ];
    return new Promise((resolve, reject) => {
        const child = spawn(fastchess, fastchessArgs, { stdio: ['ignore', 'pipe', 'pipe'] });
        let output = '';
        child.stdout.on('data', (chunk) => { output += chunk; });
        child.stderr.on('data', (chunk) => { output += chunk; });
        child.on('error', reject);
        child.on('close', (code) => {
            fs.rmSync(outname, { force: true });
            const scores = [...output.matchAll(/Score of plus vs minus: (\d+) - (\d+) - (\d+)/g)];
            if (code !== 0 || scores.length === 0) {
                reject(new Error(`fastchess failed (exit code ${code}):\n${output.slice(-2000)}`));
                return;
            }
            const [, wins, losses, draws] = scores[scores.length - 1].map(Number);
            const timeLosses = (output.match(/loses on time/g) || []).length;
            resolve({ wins, losses, draws, timeLosses });
        });
    });
}

// --- Réglage --------------------------------------------------------------------

console.log(`SPSA:         ${params.length} parameters, ${total} iterations of ${2 * settings.pairs} games`);
console.log(`Games:        ${settings.tc}, ${settings.concurrency} at a time, hash ${settings.hash} MB`);
console.log(`State:        ${settings.state}`);

let stopping = false;
process.on('SIGINT', () => {
    if (stopping) process.exit(130);
    stopping = true;
    console.log('\nStopping after this iteration (Ctrl+C again to stop now).');
});

while (state.iteration < total && !stopping) {
    const k = state.iteration + 1;
    const plus = {};
    const minus = {};
    const steps = {};
    for (const param of params) {
        const ck = param.c / k ** GAMMA;
        const ak = param.a / (A + k) ** ALPHA;
        const flip = Math.random() < 0.5 ? -1 : 1;
        const value = state.values[param.name];
        plus[param.name] = Math.round(clamp(value + ck * flip, param.min, param.max));
        minus[param.name] = Math.round(clamp(value - ck * flip, param.min, param.max));
        steps[param.name] = { ck, ak, flip };
    }
    let result;
    for (let attempt = 1; ; attempt++) {
        try {
            result = await play(plus, minus);
            break;
        } catch (error) {
            if (attempt === 3) die(error.message);
            console.error(`${error.message}\nRetrying...`);
        }
    }
    // Chaque paramètre va vers le côté gagnant : de a/c par point d'écart.
    const balance = result.wins - result.losses;
    for (const param of params) {
        const { ck, ak, flip } = steps[param.name];
        const value = state.values[param.name] + (ak / ck) * balance * flip;
        state.values[param.name] = clamp(value, param.min, param.max);
    }
    state.iteration = k;
    state.wins += result.wins;
    state.losses += result.losses;
    state.draws += result.draws;
    saveState();
    const values = params.map((p) => state.values[p.name].toFixed(2));
    fs.appendFileSync(logFile, [k, result.wins, result.losses, result.draws, ...values].join(',') + '\n');
    const time = result.timeLosses ? `, ${result.timeLosses} lost on time` : '';
    const shown = params.map((p) => `${p.name}=${state.values[p.name].toFixed(1)}`).join(' ');
    console.log(`Iteration ${k}/${total}: ${result.wins}-${result.losses}-${result.draws}${time}  ${shown}`);
}

console.log('\nValues (rounded):');
for (const param of params) {
    console.log(`  ${param.name} = ${Math.round(state.values[param.name])} (start ${param.value})`);
}
