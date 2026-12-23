// Downloads an address a user typed, but only from the public internet: the
// server sits on a home network, so an address must never reach the router or
// another machine through it. The check is on the address actually connected
// to, at every redirect.

import { lookup as resolve } from "node:dns";
import { get as httpGet } from "node:http";
import { get as httpsGet } from "node:https";
import { BlockList, isIP, type LookupFunction } from "node:net";
import { createBrotliDecompress, createGunzip } from "node:zlib";

const blocked = new BlockList();
for (const [net, bits] of [
  ["0.0.0.0", 8], ["10.0.0.0", 8], ["100.64.0.0", 10], ["127.0.0.0", 8], ["169.254.0.0", 16], ["172.16.0.0", 12],
  ["192.0.0.0", 24], ["192.168.0.0", 16], ["198.18.0.0", 15], ["224.0.0.0", 4], ["240.0.0.0", 4],
] as const) blocked.addSubnet(net, bits, "ipv4");

export function isPublicAddress(address: string): boolean {
  if (isIP(address) === 4) return !blocked.check(address, "ipv4");
  if (isIP(address) !== 6) return false;
  // Only global unicast (2000::/3), without the ranges that wrap an IPv4 address
  const first = parseInt(address.split(":")[0] || "0", 16);
  return first >= 0x2000 && first <= 0x3fff && first !== 0x2002 && !/^2001:0{0,4}:/i.test(address);
}

const publicLookup: LookupFunction = (host, options, done) => {
  resolve(host, { ...options, all: true }, (error, addresses) => {
    if (error) return done(error, "", 4);
    const open = addresses.filter((entry) => isPublicAddress(entry.address));
    if (open.length === 0) return done(Object.assign(new Error("not a public address"), { code: "EACCES" }), "", 4);
    if (options.all) return (done as any)(null, open);
    done(null, open[0]!.address, open[0]!.family);
  });
};

export function fetchPublic(address: string, maxBytes: number, redirects = 5): Promise<Buffer> {
  return new Promise((done, fail) => {
    const url = new URL(address);
    if (url.protocol !== "https:" && url.protocol !== "http:") return fail(new Error("only http and https"));
    const host = url.hostname.replace(/^\[|\]$/g, "");
    if (isIP(host) && !isPublicAddress(host)) return fail(new Error("not a public address"));
    const get = url.protocol === "https:" ? httpsGet : httpGet;
    const request = get(
      url,
      { lookup: publicLookup, signal: AbortSignal.timeout(60_000), headers: { "User-Agent": "Mozilla/5.0 marelle-server", Accept: "application/json", "Accept-Encoding": "gzip, br" } },
      (response) => {
        const status = response.statusCode ?? 0;
        if (status >= 300 && status < 400 && response.headers.location) {
          response.resume();
          if (redirects === 0) return fail(new Error("too many redirects"));
          let next: string;
          try {
            next = new URL(response.headers.location, url).href;
          } catch {
            return fail(new Error("bad redirect"));
          }
          return fetchPublic(next, maxBytes, redirects - 1).then(done, fail);
        }
        if (status !== 200) {
          response.resume();
          return fail(new Error(`answered ${status}`));
        }
        const encoding = response.headers["content-encoding"];
        const body = encoding === "gzip" ? response.pipe(createGunzip()) : encoding === "br" ? response.pipe(createBrotliDecompress()) : response;
        response.on("error", fail);
        const chunks: Buffer[] = [];
        let size = 0;
        body.on("data", (chunk: Buffer) => {
          size += chunk.length;
          if (size > maxBytes) {
            request.destroy();
            fail(new Error("the file is too large"));
          } else chunks.push(chunk);
        });
        body.on("end", () => done(Buffer.concat(chunks)));
        body.on("error", fail);
      },
    );
    request.on("error", fail);
  });
}
