FROM node:lts AS deps
WORKDIR /app
RUN corepack enable
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/web/package.json apps/web/package.json
RUN pnpm install --filter @stresslab/web...
FROM node:lts AS build
WORKDIR /app
RUN corepack enable
COPY --from=deps /app/node_modules ./node_modules
COPY --from=deps /app/apps/web/node_modules ./apps/web/node_modules
COPY . .
RUN pnpm --dir apps/web build
RUN chown -R node:node /app
USER node
EXPOSE 3000
CMD ["pnpm","--dir","apps/web","start"]
