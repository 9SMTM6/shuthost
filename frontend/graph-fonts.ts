import { type PathLike, readFileSync } from 'node:fs';
import { access, mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

const fontVariants = {
    fontRegular: '400-normal',
    fontItalic: '400-italic',
    fontSemibold: '600-normal',
    fontBold: '700-normal',
} as const;

type FontVariants = keyof typeof fontVariants;

const exists = async (path: PathLike) => {
    try {
        await access(path);
        return true;
    } catch {
        return false;
    }
};

const mapObjectAsync = async <const T extends Record<string, unknown>, R>(
    object: T,
    helperFn: (key: keyof T, value: T[keyof T]) => R | Promise<R>,
): Promise<{ [K in keyof T]: Awaited<R> }> => {
    const entries = await Promise.all(
        Object.entries(object).map(
            async ([key, value]) =>
                [
                    key,
                    await helperFn(key as keyof T, value as T[keyof T]),
                ] as const,
        ),
    );

    return Object.fromEntries(entries) as {
        [K in keyof T]: Awaited<R>;
    };
};

const loadFontVersion = async (fontName: string, version: string) => {
    const fontDir = path.join(
        __dirname,
        'src',
        'generated',
        '.fonts',
        fontName,
        version,
    );

    await mkdir(fontDir, { recursive: true });

    const loadOrFetchFont = async (key: FontVariants, variant: string) => {
        const url = `https://cdn.jsdelivr.net/fontsource/fonts/${fontName}@${version}/latin-${variant}.ttf`;
        const dest = path.join(fontDir, `${key}.ttf`);
        if (await exists(dest)) return await readFile(dest);
        console.info(`Downloading ${fontName}@${version}: ${key}...`);
        const res = await fetch(url);
        if (!res.ok) {
            throw new Error(`Failed to download ${url}: ${res.status}`);
        }
        const data = Buffer.from(await res.arrayBuffer());
        // write file in background
        writeFile(dest, data);
        return data;
    };

    return mapObjectAsync(fontVariants, loadOrFetchFont);
};

export const getGraphFonts = async () => {
    const pkg = JSON.parse(
        readFileSync(path.join(__dirname, 'package.json'), 'utf8'),
    ) as { fontsourceFonts: { inter: string } };

    return await mapObjectAsync(pkg.fontsourceFonts, loadFontVersion);
};
