-- Novo estilo de vitrine "editorial" (uiux5 no motor). Os três anteriores continuam.
ALTER TABLE subscribers
  DROP CONSTRAINT IF EXISTS subscribers_layout_style_check;

ALTER TABLE subscribers
  ADD CONSTRAINT subscribers_layout_style_check
  CHECK (layout_style IN ('ufersin', 'burgerbite', 'burgerhouse', 'editorial'));
