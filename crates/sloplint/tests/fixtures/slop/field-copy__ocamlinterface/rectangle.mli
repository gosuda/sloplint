type bounds = { left : int; top : int; width : int; height : int }
type rect = { left : int; top : int; width : int; height : int }

module type Geometry = module type of struct
  let convert (r : bounds) : rect =
    { left = r.left; top = r.top; width = r.width; height = r.height }
end
