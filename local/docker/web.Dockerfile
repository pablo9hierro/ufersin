# Build estático dos frontends Vite + nginx. Contexto = pasta do frontend.
FROM node:24-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
ARG VITE_API_BASE_URL
ARG VITE_RODOLETAS_API_URL
ARG VITE_SUPABASE_URL
ARG VITE_SUPABASE_ANON_KEY
ARG VITE_SUPABASE_SCHEMA
ARG VITE_SITE_URL
ARG VITE_ECOMMERCE_FRONTEND_URL
ARG VITE_ECOMMERCE_API_URL
ARG VITE_CONTACT_WHATSAPP
ARG VITE_CONTACT_EMAIL
RUN npm run build

FROM nginx:1.27-alpine
COPY --from=build /app/dist /usr/share/nginx/html
COPY --from=nginxconf default.conf /etc/nginx/conf.d/default.conf
EXPOSE 80
