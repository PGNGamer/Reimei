// When the sky looks how. Plain local time, no location and no network:
// the length of the day comes from the season, and the clock's own summer
// time tells which half of the world the PC is in. Where the clock has no summer
// time, the country of the language setting has to tell.
.pragma library

const names = ["night", "firstlight", "daybreak", "morning", "noon", "afternoon", "sunset", "dusk"];

// Where the sun stands in each picture: across, and above the horizon in picture
// heights. The same numbers as in tools/make-daybreak.py, except in the two
// pictures without a sun: there it is far enough down to be behind the hills.
const sun = {
    firstlight: [0.30, -0.13], daybreak: [0.32, 0.005], morning: [0.40, 0.17], noon: [0.52, 0.46],
    afternoon: [0.64, 0.20], sunset: [0.70, 0.0], dusk: [0.72, -0.13]
};
const horizon = 0.66;

const southern = ["AO", "AR", "AU", "BO", "BR", "BW", "FJ", "ID", "LS", "MG", "MW", "MZ", "NA", "NZ", "PE", "PG", "PY", "SZ", "TL", "TZ", "UY", "ZA", "ZM", "ZW"];

// How many hours the sun rises earlier on the longest day, below zero where that
// is in December. Smaller without summer time: most such places are near the equator.
function swing(january, july) {
    if (january !== july) {
        return january > july ? -1.15 : 1.15;
    }
    const country = Qt.locale().name.split("_")[1] ?? "";
    if (southern.includes(country) || january === -180) {   // (Brazil, Argentina, Uruguay)
        return -0.6;
    }
    // time zones that both halves share, with a language that does not tell: no seasons
    return [-300, -240, 120, 600].includes(january) && ["", "US", "GB"].includes(country) ? 0 : 0.6;
}

function day(now) {
    const january = -new Date(now.getFullYear(), 0, 1).getTimezoneOffset();
    const july = -new Date(now.getFullYear(), 6, 1).getTimezoneOffset();
    const summerTime = (-now.getTimezoneOffset() - Math.min(january, july)) / 60;
    // longest day at the solstice
    const dayOfYear = (now - new Date(now.getFullYear(), 0, 0)) / 86400000;
    const season = Math.cos((dayOfYear - 172) / 365.25 * 2 * Math.PI);
    const half = 6 + season * swing(january, july);
    const noon = 12 + Math.max(0, Math.min(1, summerTime));
    return { rise: noon - half, noon: noon, set: noon + half };
}

// The pictures in order, each with the hour at which it is fully shown
function hours(d) {
    return [
        ["night", d.rise - 1.9], ["firstlight", d.rise - 0.6], ["daybreak", d.rise + 0.15],
        ["morning", d.rise + (d.noon - d.rise) * 0.32], ["noon", d.noon],
        ["afternoon", d.noon + (d.set - d.noon) * 0.66], ["sunset", d.set - 0.12],
        ["dusk", d.set + 0.65], ["night", d.set + 1.9]
    ];
}

// { from, to, blend, sunX, sunY } for this moment; a sun below -0.12 cannot be seen
function at(now) {
    const list = hours(day(now));
    const hour = now.getHours() + now.getMinutes() / 60 + now.getSeconds() / 3600;
    if (hour <= list[0][1] || hour >= list[list.length - 1][1]) {
        return { from: "night", to: "night", blend: 0, sunX: 0.5, sunY: -1 };
    }
    let i = 0;
    while (hour >= list[i + 1][1]) {
        ++i;
    }
    const from = list[i][0], to = list[i + 1][0];
    const blend = (hour - list[i][1]) / (list[i + 1][1] - list[i][1]);
    const result = { from: from, to: to, blend: blend, sunX: 0.5, sunY: -1 };
    if (sun[from] && sun[to]) {
        result.sunX = sun[from][0] + (sun[to][0] - sun[from][0]) * blend;
        result.sunY = sun[from][1] + (sun[to][1] - sun[from][1]) * blend;
    }
    return result;
}

function fixed(name) {
    const spot = sun[name];
    return { from: name, to: name, blend: 0, sunX: spot ? spot[0] : 0.5, sunY: spot ? spot[1] : -1 };
}

function greeting(now) {
    const d = day(now), hour = now.getHours() + now.getMinutes() / 60;
    if (hour < 4.5) { return "Good night"; }
    if (hour < 12) { return "Good morning"; }
    if (hour < Math.max(17, Math.min(18.5, d.set))) { return "Good afternoon"; }
    return hour < 22.5 ? "Good evening" : "Good night";
}
