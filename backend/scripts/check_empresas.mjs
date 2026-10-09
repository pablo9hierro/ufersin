import pg from 'pg'
const { Client } = pg

const client = new Client({ connectionString: process.env.DATABASE_URL })
await client.connect()
const res = await client.query(
  "SELECT id, cnpj, razao_social, (certificado_base64 IS NOT NULL AND certificado_base64 <> '') AS tem_cert FROM empresas"
)
console.log(JSON.stringify(res.rows, null, 2))
await client.end()
