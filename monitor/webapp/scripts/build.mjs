import { copyFile } from 'node:fs/promises';
await Promise.all(['index.html', 'style.css'].map((f) => copyFile('src/' + f, 'dist/' + f)));
